/*
 * Forces the OpenSSL symbols used by the Solace C API into the final link.
 *
 * libsolclient references OpenSSL through *weak* undefined symbols
 * (ELF/Mach-O) or /alternatename defaults (MSVC). A weak reference does not
 * make the linker extract members from libssl.a/libcrypto.a, so unless
 * something holds a strong reference, solclient sees NULL at runtime and falls
 * back to dlopen()/LoadLibrary() of a system OpenSSL (a second OpenSSL copy,
 * or no TLS at all on iOS).
 *
 * This file plays the role of Solace's solClientSSLStaticLinkEnable.o: it
 * holds a strong reference to every OpenSSL function the 7.33 C API resolves,
 * so whichever static OpenSSL is on the link line (openssl-sys vendored, or
 * the copy bundled with solclient) is the one solclient uses.
 *
 * The symbol list is the undefined-symbol set of solClientSSLStaticLinkEnable.o
 * shipped with Solace C API 7.33.2.3. Declared as plain data so no OpenSSL
 * headers are needed; only the addresses are taken.
 */

#if defined(__GNUC__) || defined(__clang__)
#define RSOLACE_USED __attribute__((used))
#else
#define RSOLACE_USED
#endif

extern char BIO_new_fp;
extern char CRYPTO_get_ex_new_index;
extern char CRYPTO_malloc;
extern char ERR_get_error;
extern char ERR_load_BIO_strings;
extern char ERR_reason_error_string;
extern char EVP_PKEY_free;
extern char OPENSSL_init_crypto;
extern char OPENSSL_sk_new_reserve;
extern char OPENSSL_sk_num;
extern char OPENSSL_sk_pop_free;
extern char OPENSSL_sk_push;
extern char OPENSSL_sk_value;
extern char OpenSSL_version;
extern char SSL_CIPHER_find;
extern char SSL_CIPHER_get_bits;
extern char SSL_CIPHER_get_handshake_digest;
extern char SSL_CIPHER_get_name;
extern char SSL_CTX_ctrl;
extern char SSL_CTX_free;
extern char SSL_CTX_get_cert_store;
extern char SSL_CTX_load_verify_locations;
extern char SSL_CTX_new;
extern char SSL_CTX_set1_param;
extern char SSL_CTX_set_default_passwd_cb;
extern char SSL_CTX_set_default_passwd_cb_userdata;
extern char SSL_CTX_set_keylog_callback;
extern char SSL_CTX_set_options;
extern char SSL_CTX_set_security_level;
extern char SSL_CTX_set_session_id_context;
extern char SSL_CTX_use_PrivateKey_file;
extern char SSL_CTX_use_certificate_chain_file;
extern char SSL_SESSION_free;
extern char SSL_SESSION_new;
extern char SSL_SESSION_set1_master_key;
extern char SSL_SESSION_set_cipher;
extern char SSL_SESSION_set_protocol_version;
extern char SSL_accept;
extern char SSL_alert_desc_string_long;
extern char SSL_alert_type_string_long;
extern char SSL_connect;
extern char SSL_ctrl;
extern char SSL_free;
extern char SSL_get_cipher_list;
extern char SSL_get_current_cipher;
extern char SSL_get_error;
extern char SSL_get_ex_data;
extern char SSL_get_ex_data_X509_STORE_CTX_idx;
extern char SSL_get_version;
extern char SSL_new;
extern char SSL_pending;
extern char SSL_read;
extern char SSL_set_cipher_list;
extern char SSL_set_ciphersuites;
extern char SSL_set_ex_data;
extern char SSL_set_fd;
extern char SSL_set_info_callback;
extern char SSL_set_options;
extern char SSL_set_psk_client_callback;
extern char SSL_set_psk_use_session_callback;
extern char SSL_set_read_ahead;
extern char SSL_set_verify;
extern char SSL_set_verify_depth;
extern char SSL_shutdown;
extern char SSL_state_string_long;
extern char SSL_use_PrivateKey_ASN1;
extern char SSL_use_cert_and_key;
extern char SSL_use_certificate_ASN1;
extern char SSL_write;
extern char TLS_method;
extern char X509_NAME_get_text_by_NID;
extern char X509_NAME_oneline;
extern char X509_OBJECT_get0_X509;
extern char X509_OBJECT_get_type;
extern char X509_STORE_CTX_get_current_cert;
extern char X509_STORE_CTX_get_error;
extern char X509_STORE_CTX_get_error_depth;
extern char X509_STORE_CTX_get_ex_data;
extern char X509_STORE_CTX_set_error;
extern char X509_STORE_add_cert;
extern char X509_STORE_get0_objects;
extern char X509_VERIFY_PARAM_free;
extern char X509_VERIFY_PARAM_new;
extern char X509_VERIFY_PARAM_set1_host;
extern char X509_VERIFY_PARAM_set1_ip_asc;
extern char X509_VERIFY_PARAM_set_hostflags;
extern char X509_free;
extern char X509_get_issuer_name;
extern char X509_get_subject_name;
extern char X509_print_ex;
extern char X509_verify_cert_error_string;
extern char d2i_PrivateKey;
extern char d2i_X509;

RSOLACE_USED const void *const rsolace_solclient_ssl_static_link[] = {
    &BIO_new_fp,
    &CRYPTO_get_ex_new_index,
    &CRYPTO_malloc,
    &ERR_get_error,
    &ERR_load_BIO_strings,
    &ERR_reason_error_string,
    &EVP_PKEY_free,
    &OPENSSL_init_crypto,
    &OPENSSL_sk_new_reserve,
    &OPENSSL_sk_num,
    &OPENSSL_sk_pop_free,
    &OPENSSL_sk_push,
    &OPENSSL_sk_value,
    &OpenSSL_version,
    &SSL_CIPHER_find,
    &SSL_CIPHER_get_bits,
    &SSL_CIPHER_get_handshake_digest,
    &SSL_CIPHER_get_name,
    &SSL_CTX_ctrl,
    &SSL_CTX_free,
    &SSL_CTX_get_cert_store,
    &SSL_CTX_load_verify_locations,
    &SSL_CTX_new,
    &SSL_CTX_set1_param,
    &SSL_CTX_set_default_passwd_cb,
    &SSL_CTX_set_default_passwd_cb_userdata,
    &SSL_CTX_set_keylog_callback,
    &SSL_CTX_set_options,
    &SSL_CTX_set_security_level,
    &SSL_CTX_set_session_id_context,
    &SSL_CTX_use_PrivateKey_file,
    &SSL_CTX_use_certificate_chain_file,
    &SSL_SESSION_free,
    &SSL_SESSION_new,
    &SSL_SESSION_set1_master_key,
    &SSL_SESSION_set_cipher,
    &SSL_SESSION_set_protocol_version,
    &SSL_accept,
    &SSL_alert_desc_string_long,
    &SSL_alert_type_string_long,
    &SSL_connect,
    &SSL_ctrl,
    &SSL_free,
    &SSL_get_cipher_list,
    &SSL_get_current_cipher,
    &SSL_get_error,
    &SSL_get_ex_data,
    &SSL_get_ex_data_X509_STORE_CTX_idx,
    &SSL_get_version,
    &SSL_new,
    &SSL_pending,
    &SSL_read,
    &SSL_set_cipher_list,
    &SSL_set_ciphersuites,
    &SSL_set_ex_data,
    &SSL_set_fd,
    &SSL_set_info_callback,
    &SSL_set_options,
    &SSL_set_psk_client_callback,
    &SSL_set_psk_use_session_callback,
    &SSL_set_read_ahead,
    &SSL_set_verify,
    &SSL_set_verify_depth,
    &SSL_shutdown,
    &SSL_state_string_long,
    &SSL_use_PrivateKey_ASN1,
    &SSL_use_cert_and_key,
    &SSL_use_certificate_ASN1,
    &SSL_write,
    &TLS_method,
    &X509_NAME_get_text_by_NID,
    &X509_NAME_oneline,
    &X509_OBJECT_get0_X509,
    &X509_OBJECT_get_type,
    &X509_STORE_CTX_get_current_cert,
    &X509_STORE_CTX_get_error,
    &X509_STORE_CTX_get_error_depth,
    &X509_STORE_CTX_get_ex_data,
    &X509_STORE_CTX_set_error,
    &X509_STORE_add_cert,
    &X509_STORE_get0_objects,
    &X509_VERIFY_PARAM_free,
    &X509_VERIFY_PARAM_new,
    &X509_VERIFY_PARAM_set1_host,
    &X509_VERIFY_PARAM_set1_ip_asc,
    &X509_VERIFY_PARAM_set_hostflags,
    &X509_free,
    &X509_get_issuer_name,
    &X509_get_subject_name,
    &X509_print_ex,
    &X509_verify_cert_error_string,
    &d2i_PrivateKey,
    &d2i_X509,
};
