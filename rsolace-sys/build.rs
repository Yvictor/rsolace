// Build script for rsolace-sys.
//
// Locates a Solace C API (solclient) distribution, links `libsolclient`
// statically, decides where OpenSSL comes from, and regenerates bindings.
//
// Where solclient comes from (first match wins):
//   1. `SOLCLIENT_DIR`      - an already extracted package directory
//                             (the one containing `include/` and `lib/`).
//   2. `SOLCLIENT_URL_BASE` - base URL; `<base>/<tarball name>` is downloaded
//                             into OUT_DIR and extracted there. An optional
//                             `SOLCLIENT_AUTH_HEADER` ("Name: value", e.g.
//                             "JOB-TOKEN: ..." or "PRIVATE-TOKEN: ...") is
//                             sent with the request and never printed.
//   3. default: `<tarball name>` from the rsolace GitHub release `0.0.0`
//      (https://github.com/Yvictor/rsolace/releases/download/0.0.0/).
//      SOLCLIENT_AUTH_HEADER is never sent to this default location.
//
// OpenSSL (see Cargo.toml features):
//   * `openssl` / `openssl-vendored` (default): OpenSSL is provided by
//     `openssl-sys`. rsolace-sys emits no ssl/crypto link lines of its own,
//     so the binary carries exactly the one OpenSSL that openssl-sys links
//     (cargo allows a single `links = "openssl"` crate per graph).
//   * `bundled-openssl`: link the static OpenSSL shipped inside the solclient
//     package (macOS, iOS only). Must not be combined with openssl-sys
//     anywhere in the final binary.
//   * none: no OpenSSL is linked; solclient loads a system OpenSSL at runtime
//     (libssl.so.3 / libssl-3.dll) when TLS is used. Linux and Windows only:
//     ld64 insists on resolving the weak OpenSSL references at link time.
//   With `openssl*` or `bundled-openssl`, a small C stub holding strong
//   references to the OpenSSL symbols solclient uses is linked
//   (`csrc/ssl_static_link.c`, the equivalent of Solace's
//   `solClientSSLStaticLinkEnable.o`), because libsolclient only references
//   OpenSSL weakly and would otherwise fall back to dlopen.

use std::env;
use std::hash::{Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// Solace C API version. The only place the version is spelled out.
const SOLCLIENT_VERSION: &str = "7.33.2.3";

const ENV_DIR: &str = "SOLCLIENT_DIR";
const ENV_URL_BASE: &str = "SOLCLIENT_URL_BASE";
const ENV_AUTH_HEADER: &str = "SOLCLIENT_AUTH_HEADER";
/// Public location of the Solace packages (GitHub release `0.0.0` of rsolace).
const DEFAULT_URL_BASE: &str = "https://github.com/Yvictor/rsolace/releases/download/0.0.0";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Platform {
    MacOs,
    Ios,
    LinuxGnuX86_64,
    LinuxGnuAarch64,
    LinuxMuslX86_64,
    WindowsMsvc,
}

impl Platform {
    fn detect(os: &str, arch: &str, target_env: &str) -> Platform {
        match (os, arch, target_env) {
            ("macos", _, _) => Platform::MacOs,
            ("ios", _, _) => Platform::Ios,
            ("linux", "x86_64", "gnu") => Platform::LinuxGnuX86_64,
            ("linux", "aarch64", "gnu") => Platform::LinuxGnuAarch64,
            ("linux", "x86_64", "musl") => Platform::LinuxMuslX86_64,
            ("windows", "x86_64" | "x86", "msvc") => Platform::WindowsMsvc,
            _ => panic!(
                "rsolace-sys: no Solace C API package for target os={os} arch={arch} env={target_env}"
            ),
        }
    }

    /// File name of the Solace distribution tarball for this platform.
    fn tarball_name(self) -> String {
        let v = SOLCLIENT_VERSION;
        match self {
            Platform::MacOs => format!("solclient_Darwin-universal2_opt_{v}.tar.gz"),
            Platform::Ios => format!("solclient_ios_opt_{v}.tar.gz"),
            Platform::LinuxGnuX86_64 => format!("solclient_Linux26-x86_64_opt_{v}.tar.gz"),
            Platform::LinuxGnuAarch64 => format!("solclient_Linux-aarch64_opt_{v}.tar.gz"),
            Platform::LinuxMuslX86_64 => format!("solclient_Linux_musl-x86_64_opt_{v}.tar.gz"),
            Platform::WindowsMsvc => format!("solclient_Win_vs2015_{v}.tar.gz"),
        }
    }

    fn is_apple(self) -> bool {
        matches!(self, Platform::MacOs | Platform::Ios)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SslMode {
    /// OpenSSL comes from the openssl-sys crate.
    OpensslSys,
    /// OpenSSL static libs shipped in the solclient package.
    Bundled,
    /// Nothing linked; solclient dlopens a system OpenSSL at runtime.
    Runtime,
}

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    println!("cargo:rustc-check-cfg=cfg(rsolace_bindgen)");
    println!("cargo:rustc-env=RSOLACE_SOLCLIENT_VERSION={SOLCLIENT_VERSION}");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-changed=csrc/ssl_static_link.c");
    println!("cargo:rerun-if-env-changed={ENV_DIR}");
    println!("cargo:rerun-if-env-changed={ENV_URL_BASE}");
    println!("cargo:rerun-if-env-changed={ENV_AUTH_HEADER}");
    println!("cargo:rerun-if-env-changed=DOCS_RS");

    // docs.rs: no network, no native libs; use the checked-in bindings.
    if env::var_os("DOCS_RS").is_some() {
        println!("cargo:warning=docs.rs build: skipping Solace C API; using checked-in bindings");
        return;
    }

    let platform = Platform::detect(&target_os, &target_arch, &target_env);
    let ssl_mode = ssl_mode();
    let sol_dir = locate_solclient(platform, &out_dir);
    let lib_dir = sol_dir.join("lib");
    let link_dir = out_dir.join("link");
    std::fs::create_dir_all(&link_dir).unwrap();
    println!("cargo:rustc-link-search=native={}", link_dir.display());

    link_solclient(platform, &target_arch, &lib_dir, &link_dir);
    link_openssl(platform, ssl_mode, &target_arch, &lib_dir, &link_dir);
    generate_bindings(platform, &sol_dir, &out_dir);
}

fn ssl_mode() -> SslMode {
    let openssl = env::var_os("CARGO_FEATURE_OPENSSL").is_some();
    let bundled = env::var_os("CARGO_FEATURE_BUNDLED_OPENSSL").is_some();
    match (openssl, bundled) {
        (true, true) => panic!(
            "rsolace-sys: features `openssl`/`openssl-vendored` and `bundled-openssl` are mutually \
             exclusive (two OpenSSL copies). Use `default-features = false, features = [\"bundled-openssl\"]` \
             to opt into the solclient-bundled OpenSSL."
        ),
        (true, false) => SslMode::OpensslSys,
        (false, true) => SslMode::Bundled,
        (false, false) => SslMode::Runtime,
    }
}

// ---------------------------------------------------------------------------
// Locating / fetching the Solace package
// ---------------------------------------------------------------------------

fn locate_solclient(platform: Platform, out_dir: &Path) -> PathBuf {
    if let Some(dir) = env::var_os(ENV_DIR) {
        let dir = PathBuf::from(dir);
        check_solclient_dir(&dir, ENV_DIR);
        println!("cargo:rerun-if-changed={}", dir.join("include").display());
        println!("cargo:rerun-if-changed={}", dir.join("lib").display());
        return dir;
    }

    let name = platform.tarball_name();
    // SOLCLIENT_AUTH_HEADER is only ever sent to an explicitly configured
    // SOLCLIENT_URL_BASE, never to the public default.
    let (base, use_auth, source) = match env::var(ENV_URL_BASE) {
        Ok(base) => (base, true, ENV_URL_BASE),
        Err(_) => (DEFAULT_URL_BASE.to_string(), false, "default download"),
    };
    let mut url = reqwest::Url::parse(&base)
        .unwrap_or_else(|_| panic!("rsolace-sys: invalid {ENV_URL_BASE}"));
    if !matches!(url.scheme(), "http" | "https") {
        panic!("rsolace-sys: {ENV_URL_BASE} must use HTTP or HTTPS");
    }
    url.path_segments_mut()
        .unwrap_or_else(|_| panic!("rsolace-sys: invalid {ENV_URL_BASE}"))
        .pop_if_empty()
        .push(&name);
    url.set_fragment(None);
    // Keep cache invalidation sensitive to URL changes without storing credentials.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    let cache_key = hasher.finish().to_le_bytes();
    let dest = out_dir.join(format!("solclient-{SOLCLIENT_VERSION}"));
    let marker = dest.join(".rsolace-extracted");
    if std::fs::read(&marker).ok().as_deref() != Some(&cache_key[..]) {
        let mut display_url = url.clone();
        display_url.set_query(None);
        display_url.set_password(None).expect("expected a URL with a host");
        display_url.set_username("").expect("expected a URL with a host");
        let bytes = download(url, &display_url, use_auth);
        // Keep the tarball next to the extracted tree for inspection (checksums).
        std::fs::write(out_dir.join(&name), &bytes).unwrap();
        if dest.exists() {
            std::fs::remove_dir_all(&dest).unwrap();
        }
        extract_tar_gz(&bytes, &dest).unwrap_or_else(|e| {
            panic!(
                "rsolace-sys: extracting {display_url} failed: {e}. Set {ENV_DIR} to an extracted \
                 package or {ENV_URL_BASE} to another location of {name}."
            )
        });
        std::fs::write(&marker, cache_key).unwrap();
    }
    check_solclient_dir(&dest, source);
    dest
}

fn check_solclient_dir(dir: &Path, source: &str) {
    let header = dir.join("include/solclient/solClient.h");
    if !header.is_file() || !dir.join("lib").is_dir() {
        panic!(
            "rsolace-sys: {source} -> {} does not look like a Solace C API package \
             (expected include/solclient/solClient.h and lib/)",
            dir.display()
        );
    }
}

fn download(request_url: reqwest::Url, display_url: &reqwest::Url, use_auth: bool) -> Vec<u8> {
    println!("rsolace-sys: downloading {display_url}");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(60 * 5))
        .build()
        .unwrap();
    let mut req = client.get(request_url);
    if let (true, Ok(h)) = (use_auth, env::var(ENV_AUTH_HEADER)) {
        let (name, value) = h.split_once(':').unwrap_or_else(|| {
            panic!("rsolace-sys: {ENV_AUTH_HEADER} must look like \"Name: value\"")
        });
        let mut value = reqwest::header::HeaderValue::from_str(value.trim())
            .unwrap_or_else(|_| panic!("rsolace-sys: {ENV_AUTH_HEADER} has an invalid value"));
        value.set_sensitive(true);
        req = req.header(name.trim(), value);
    }
    let resp = req
        .send()
        .unwrap_or_else(|e| panic!("rsolace-sys: request to {display_url} failed: {}", e.without_url()));
    let status = resp.status();
    if !status.is_success() {
        panic!("rsolace-sys: GET {display_url} returned HTTP {status}");
    }
    let bytes = resp
        .bytes()
        .unwrap_or_else(|e| panic!("rsolace-sys: reading {display_url} failed: {}", e.without_url()));
    println!("rsolace-sys: downloaded {} bytes", bytes.len());
    bytes.to_vec()
}

/// Extract a Solace tarball, dropping its top-level directory
/// (`solclient-7.33.2.3/`, `solclient/`, `solclient_Darwin-.../`).
fn extract_tar_gz(bytes: &[u8], dest: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    std::fs::create_dir_all(dest)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let stripped: PathBuf = path.components().skip(1).collect();
        if stripped.as_os_str().is_empty() {
            continue;
        }
        if !stripped
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("refusing tarball entry {}", path.display()),
            ));
        }
        entry.unpack(dest.join(&stripped))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Linking
// ---------------------------------------------------------------------------

/// Static archives are staged into `link_dir`, which is the only search path
/// emitted on Unix targets: the Solace `lib/` directories also hold
/// `libsolclient.dylib` / `libsolclient.so` / `libssl.dylib`, which ld would
/// pick over the `.a` when an executable is linked straight from this crate.
fn stage(src: &Path, link_dir: &Path, name: &str) {
    let dst = link_dir.join(name);
    std::fs::copy(src, &dst).unwrap_or_else(|e| {
        panic!(
            "rsolace-sys: copy {} -> {}: {e}",
            src.display(),
            dst.display()
        )
    });
}

fn link_solclient(platform: Platform, target_arch: &str, lib_dir: &Path, link_dir: &Path) {
    match platform {
        Platform::WindowsMsvc => {
            let arch_dir = lib_dir.join(if target_arch == "x86" {
                "Win32"
            } else {
                "Win64"
            });
            println!("cargo:rustc-link-search=native={}", arch_dir.display());
            println!("cargo:rustc-link-lib=static=libsolclient_s");
        }
        Platform::Ios => {
            // Thin the fat archive to the target slice.
            let arch = apple_arch(target_arch);
            lipo_thin(
                &lib_dir.join("libsolclient.a"),
                arch,
                &link_dir.join("libsolclient.a"),
            );
            println!("cargo:rustc-link-lib=static=solclient");
            // The iOS logging wrapper uses NSLog and NSObject.
            println!("cargo:rustc-link-lib=framework=Foundation");
        }
        _ => {
            stage(&lib_dir.join("libsolclient.a"), link_dir, "libsolclient.a");
            println!("cargo:rustc-link-lib=static=solclient");
        }
    }
    if platform == Platform::MacOs {
        println!("cargo:rustc-link-lib=dylib=gssapi_krb5");
    }
}

fn link_openssl(
    platform: Platform,
    mode: SslMode,
    target_arch: &str,
    lib_dir: &Path,
    link_dir: &Path,
) {
    match mode {
        SslMode::Runtime => {
            if platform.is_apple() {
                // ld64 still requires weak references to resolve at link time,
                // so libsolclient.a cannot link without an OpenSSL here.
                panic!(
                    "rsolace-sys: {platform:?} needs an OpenSSL at link time. Enable \
                     `openssl-vendored` (default), `openssl` or `bundled-openssl`."
                );
            }
            println!("cargo:warning=rsolace-sys: no OpenSSL feature enabled. TLS requires libssl 3 at runtime (libssl.so.3 on Linux or libssl-3.dll on Windows).");
            return;
        }
        SslMode::OpensslSys => {
            // openssl-sys (a dependency, see lib.rs) emits the ssl/crypto
            // link lines; nothing to add here besides the reference stub.
        }
        SslMode::Bundled => match platform {
            Platform::MacOs => {
                // libssl.a / libcrypto.a (OpenSSL 3.0.8) ship next to libsolclient.a.
                stage(&lib_dir.join("libssl.a"), link_dir, "libssl.a");
                stage(&lib_dir.join("libcrypto.a"), link_dir, "libcrypto.a");
                println!("cargo:rustc-link-lib=static=ssl");
                println!("cargo:rustc-link-lib=static=crypto");
            }
            Platform::Ios => {
                let arch = apple_arch(target_arch);
                lipo_thin(&lib_dir.join("libssl-universal.a"), arch, &link_dir.join("libssl.a"));
                lipo_thin(&lib_dir.join("libcrypto-universal.a"), arch, &link_dir.join("libcrypto.a"));
                println!("cargo:rustc-link-lib=static=ssl");
                println!("cargo:rustc-link-lib=static=crypto");
            }
            other => panic!(
                "rsolace-sys: `bundled-openssl` is only available for macOS and iOS; the Solace \
                 {SOLCLIENT_VERSION} package for {other:?} ships no static OpenSSL. Use the default \
                 `openssl-vendored` feature instead."
            ),
        },
    }
    compile_ssl_reference_stub(link_dir);
}

fn compile_ssl_reference_stub(link_dir: &Path) {
    cc::Build::new()
        .file("csrc/ssl_static_link.c")
        .cargo_metadata(false)
        .out_dir(link_dir)
        .compile("rsolace_ssl_static_link");
    // Nothing in Rust references the stub, so force it in.
    println!("cargo:rustc-link-lib=static:+whole-archive=rsolace_ssl_static_link");
}

fn apple_arch(target_arch: &str) -> &'static str {
    match target_arch {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("rsolace-sys: unsupported Apple arch {other}"),
    }
}

fn lipo_thin(src: &Path, arch: &str, dst: &Path) {
    let status = Command::new("lipo")
        .arg(src)
        .args(["-thin", arch, "-output"])
        .arg(dst)
        .status()
        .unwrap_or_else(|e| panic!("rsolace-sys: failed to run lipo: {e}"));
    if !status.success() {
        panic!("rsolace-sys: lipo -thin {arch} {} failed", src.display());
    }
}

// ---------------------------------------------------------------------------
// Bindings
// ---------------------------------------------------------------------------

fn generate_bindings(platform: Platform, sol_dir: &Path, out_dir: &Path) {
    let include = sol_dir.join("include");
    let mut builder = bindgen::Builder::default()
        .header("wrapper.h")
        .clang_arg(format!("-I{}", include.display()))
        .allowlist_function("^solClient_.*")
        .allowlist_var("^SOLCLIENT_.*")
        .size_t_is_usize(true)
        .generate_comments(false);
    if platform == Platform::WindowsMsvc {
        // We link libsolclient_s.lib; keep the headers from declaring dllimport.
        builder = builder.clang_arg("-DSOLCLIENT_STATIC_LIB");
    }
    if platform.is_apple() {
        println!("cargo:rerun-if-env-changed=SDKROOT");
    }
    builder
        .generate()
        .expect("rsolace-sys: unable to generate bindings")
        .write_to_file(out_dir.join("solace_bindings.rs"))
        .expect("rsolace-sys: couldn't write bindings");
    println!("cargo:rustc-cfg=rsolace_bindgen");
}
