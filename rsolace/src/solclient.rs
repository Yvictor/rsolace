use super::solcache::CacheSessionProps;
use super::solevent::SolEvent;
use super::solmsg::{SolMsg, SolMsgError};
// Re-export for backward compatibility
pub use super::solprops::SessionProps;
use super::types::{
    ErrorInfo, SolClientCacheRequestFlags, SolClientLogLevel, SolClientReturnCode,
    SolClientSessionCapability, SolClientSessionEvent, SolClientSubscribeFlags,
};
use super::utils::ConvertToCString;
use dashmap::DashMap;
use enum_primitive::FromPrimitive;
use snafu::prelude::{ensure, Snafu};
use snafu::ResultExt;
// use std::borrow::Cow;
use std::ffi::{c_void, CString};
use std::option::Option;
use std::os::raw::c_char;
use std::pin::Pin;
use std::ptr::{null, null_mut};
use std::time::Duration;
// TODO fn pointer to struct
#[cfg(feature = "channel")]
use kanal::{bounded, unbounded, Receiver, Sender};
// Async kanal imports for future async support
#[cfg(all(feature = "channel", feature = "tokio"))]
use kanal::{bounded_async, AsyncReceiver, AsyncSender};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Maximum time `modify_client_info` will wait for the asynchronous
/// `SOLCLIENT_SESSION_EVENT_MODIFYPROP_OK` / `_FAIL` confirmation.
///
/// Matches Solace's documented default of
/// `SOLCLIENT_SESSION_PROP_DEFAULT_MODIFYPROP_TIMEOUT_MS = 10000`.
const MODIFY_CLIENT_INFO_TIMEOUT_MS: u64 = 10_000;

/// Most messages one [`SolClient::send_multiple_msg_written`] call accepts
/// (`SOLCLIENT_SESSION_SEND_MULTIPLE_LIMIT`).
pub const SEND_MULTIPLE_LIMIT: usize = rsolace_sys::SOLCLIENT_SESSION_SEND_MULTIPLE_LIMIT as usize;
// #[cfg_attr(feature = "tokio", derive(Debug, Clone))]

#[derive(Debug, Snafu, PartialEq)]
pub enum SolClientError {
    #[snafu(display("SolClient context create Error"))]
    ContextCreate,
    #[snafu(display("SolClient send request {topic}, code: {code:?}, Error {error:?}"))]
    SendRequest {
        topic: String,
        code: SolClientReturnCode,
        error: ErrorInfo,
    },
    #[snafu(display("SolClient send cache request {topic}, request_id: {request_id}, code: {code:?}, Error {error:?}"))]
    SendCacheRequest {
        topic: String,
        request_id: u64,
        code: SolClientReturnCode,
        error: ErrorInfo,
    },
    #[snafu(display("SolClient inside {}", source))]
    SolMsg { source: SolMsgError },
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct SolClientRxCallbackInfo {
    pub callback_p: rsolace_sys::solClient_flow_rxMsgCallbackFunc_t,
    // pub user_p: i32,
    pub user_p: *mut c_void,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct SolClinetEventCallbackInfo {
    pub callback_p: rsolace_sys::solClient_session_eventCallbackFunc_t,
    // pub user_p: i32,
    pub user_p: *mut c_void,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct SolClientRxMsgCallbackInfo {
    pub callback_p: rsolace_sys::solClient_flow_rxMsgCallbackFunc_t,
    // pub user_p: i32,
    pub user_p: *mut c_void,
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
#[allow(non_snake_case)]
pub struct SolClientFuncInfo {
    pub rxInfo: SolClientRxCallbackInfo,
    pub eventInfo: SolClinetEventCallbackInfo,
    pub rxMsgInfo: SolClientRxMsgCallbackInfo,
}

impl From<SolClientFuncInfo> for rsolace_sys::solClient_session_createFuncInfo_t {
    fn from(value: SolClientFuncInfo) -> Self {
        Self {
            rxMsgInfo: rsolace_sys::solClient_session_createRxMsgCallbackFuncInfo_t {
                callback_p: value.rxMsgInfo.callback_p,
                // user_p: value.rxMsgInfo.user_p as *mut _,
                user_p: value.rxMsgInfo.user_p,
            },
            eventInfo: rsolace_sys::solClient_session_createEventCallbackFuncInfo_t {
                callback_p: value.eventInfo.callback_p,
                // user_p: value.eventInfo.user_p as *mut _,
                user_p: value.eventInfo.user_p,
            },
            rxInfo: rsolace_sys::solClient_session_createRxCallbackFuncInfo {
                callback_p: null_mut(),
                // user_p: value.rxInfo.user_p as *mut _,
                user_p: value.rxInfo.user_p,
            },
        }
    }
}

struct SolClientInner {
    // context_p: i32,
    context_p: rsolace_sys::solClient_opaqueContext_pt,
    // context_func_info: rsolace_sys::solClient_context_createFuncInfo_t,
    // session_p: rsolace_sys::solClient_opaqueSession_pt,
    // session_p: Option<i32>,
    // session_p: i32,
    session_p: rsolace_sys::solClient_opaqueSession_pt,
    // session_func_info: Option<rsolace_sys::solClient_session_createFuncInfo_t>,
    // session_func_info: Option<i32>,
    session_func_info: Option<SolClientFuncInfo>,
    #[cfg(feature = "raw")]
    rx_msg_callback: Option<fn(&mut Self, SolMsg)>,
    #[cfg(feature = "raw")]
    rx_event_callback: Option<fn(&mut Self, SolEvent)>,
    #[cfg(feature = "channel")]
    msg_sender: Sender<SolMsg>,
    #[cfg(feature = "channel")]
    msg_receiver: Receiver<SolMsg>,
    #[cfg(feature = "channel")]
    p2p_sender: Sender<SolMsg>,
    #[cfg(feature = "channel")]
    p2p_receiver: Receiver<SolMsg>,
    #[cfg(feature = "channel")]
    request_sender: Sender<SolMsg>,
    #[cfg(feature = "channel")]
    request_receiver: Receiver<SolMsg>,
    #[cfg(feature = "channel")]
    event_sender: Sender<SolEvent>,
    #[cfg(feature = "channel")]
    event_receiver: Receiver<SolEvent>,
    #[cfg(feature = "channel")]
    // request_reply_map: Arc<DashMap<String, Sender<SolMsg>>>,
    request_reply_map: DashMap<String, Sender<SolMsg>>,
    #[cfg(all(feature = "channel", feature = "tokio"))]
    // async_request_reply_map: Arc<DashMap<String, AsyncSender<SolMsg>>>,
    async_request_reply_map: DashMap<String, AsyncSender<SolMsg>>,
    /// Monotonic counter used to generate unique correlation tags for
    /// non-blocking session-modify operations. Starts at 1 so a `null`
    /// correlation pointer is always distinguishable from a valid tag.
    #[cfg(feature = "channel")]
    next_modify_prop_tag: AtomicUsize,
    /// One-shot waiters keyed by correlation tag for in-flight
    /// `solClient_session_modifyClientInfo` calls. The event callback
    /// resolves the matching waiter with the `ModifyPropOk` /
    /// `ModifyPropFail` outcome reported by the C API.
    #[cfg(feature = "channel")]
    modify_prop_waiters: DashMap<usize, Sender<SolClientSessionEvent>>,
}

/// Topic of the request a reply answers: the server sets the reply's
/// reply-to to the original request topic.
#[cfg(feature = "channel")]
fn reply_topic(msg: &SolMsg) -> String {
    msg.get_reply_topic().unwrap_or_else(|_| "unknown".into())
}

/// Log the outcome of handing a reply to its requester's channel.
/// `Ok(false)` means the channel was full. Returns true if delivered.
#[cfg(feature = "channel")]
fn log_reply_send(result: Result<bool, kanal::SendError>, corr_id: &str, topic: &str) -> bool {
    match result {
        Ok(true) => {
            tracing::debug!("resp sended corrid: {}", corr_id);
            true
        }
        Err(kanal::SendError::ReceiveClosed) => {
            tracing::warn!(
                "late reply discarded, requester already gave up (timed out or cancelled): corr_id={} topic={}",
                corr_id,
                topic
            );
            false
        }
        Ok(false) => {
            tracing::error!("reply channel full: corr_id={} topic={}", corr_id, topic);
            false
        }
        Err(e) => {
            tracing::error!(
                "send reply to channel error: {:?} corr_id={} topic={}",
                e,
                corr_id,
                topic
            );
            false
        }
    }
}

pub struct SolClient {
    inner: Pin<Box<SolClientInner>>,
}

impl Default for SolClient {
    fn default() -> Self {
        Self::new(SolClientLogLevel::Notice).unwrap()
    }
}

impl SolClient {
    // Helper method to access inner safely
    fn inner(&self) -> &SolClientInner {
        &*self.inner
    }

    fn inner_mut(&mut self) -> &mut SolClientInner {
        self.inner.as_mut().get_mut()
    }

    /// Cleanly disconnect and destroy the current session, if any.
    /// After this call, `session_p` is null and safe to overwrite.
    fn destroy_session(&mut self) {
        unsafe {
            if !self.inner().session_p.is_null() {
                rsolace_sys::solClient_session_disconnect(self.inner().session_p);
                let mut session_p = self.inner().session_p;
                rsolace_sys::solClient_session_destroy(&mut session_p);
                self.inner_mut().session_p = std::ptr::null_mut();
                self.inner_mut().session_func_info = None;
            }
        }
        // Clear pending request/reply maps to unblock any waiting callers
        #[cfg(feature = "channel")]
        self.inner().request_reply_map.clear();
        #[cfg(all(feature = "channel", feature = "tokio"))]
        self.inner().async_request_reply_map.clear();
        // Drop any pending modify_client_info waiters. Dropping the senders
        // closes the channels so `recv_timeout` returns immediately instead
        // of blocking the full 10s when the session is torn down.
        #[cfg(feature = "channel")]
        self.inner().modify_prop_waiters.clear();
    }

    pub fn new(log_level: SolClientLogLevel) -> Result<SolClient, SolClientError> {
        let mut context_p: rsolace_sys::solClient_opaqueContext_pt = null_mut();
        let session_p: rsolace_sys::solClient_opaqueSession_pt = null_mut();
        unsafe {
            rsolace_sys::solClient_initialize(
                log_level as rsolace_sys::solClient_log_level_t,
                null_mut(),
            );
            let nullptr: *mut std::ffi::c_void = null_mut();
            let mut conext_props: [*const c_char; 3] = [
                rsolace_sys::SOLCLIENT_CONTEXT_PROP_CREATE_THREAD.as_ptr() as *const c_char,
                rsolace_sys::SOLCLIENT_PROP_ENABLE_VAL.as_ptr() as *const c_char,
                null(),
            ];
            let conext_props_ptr: rsolace_sys::solClient_propertyArray_pt =
                conext_props.as_mut_ptr();

            let mut context_func_info: rsolace_sys::solClient_context_createFuncInfo_t =
                rsolace_sys::solClient_context_createFuncInfo {
                    regFdInfo: rsolace_sys::solClient_context_createRegisterFdFuncInfo {
                        regFdFunc_p: None,
                        unregFdFunc_p: None,
                        user_p: nullptr,
                    },
                };
            tracing::debug!("context_p: {:?}", context_p);
            let rt_code = rsolace_sys::solClient_context_create(
                conext_props_ptr,
                &mut context_p,
                &mut context_func_info,
                std::mem::size_of::<rsolace_sys::solClient_context_createFuncInfo>(),
            );
            tracing::debug!("context_p: {:?}", context_p);
            ensure!(
                rt_code == rsolace_sys::solClient_returnCode_SOLCLIENT_OK,
                ContextCreateSnafu
            );

            let (msg_sender, msg_receiver) = unbounded();
            let (p2p_sender, p2p_receiver) = unbounded();
            let (request_sender, request_receiver) = unbounded();
            let (event_sender, envent_receiver) = unbounded();

            let inner = SolClientInner {
                // context_p: context_p as i32,
                context_p,
                // context_func_info: context_func_info,
                // session_p: session_p as i32,
                session_p,
                session_func_info: None,
                #[cfg(feature = "raw")]
                rx_msg_callback: None,
                #[cfg(feature = "raw")]
                rx_event_callback: None,
                #[cfg(feature = "channel")]
                msg_sender,
                #[cfg(feature = "channel")]
                msg_receiver,
                #[cfg(feature = "channel")]
                p2p_sender,
                #[cfg(feature = "channel")]
                p2p_receiver,
                #[cfg(feature = "channel")]
                request_sender,
                #[cfg(feature = "channel")]
                request_receiver,
                #[cfg(feature = "channel")]
                event_sender,
                #[cfg(feature = "channel")]
                event_receiver: envent_receiver,
                #[cfg(feature = "channel")]
                // request_reply_map: Arc::new(DashMap::new()),
                request_reply_map: DashMap::new(),
                #[cfg(all(feature = "channel", feature = "tokio"))]
                // async_request_reply_map: Arc::new(DashMap::new()),
                async_request_reply_map: DashMap::new(),
                #[cfg(feature = "channel")]
                // Start at 1: 0 would round-trip to a null pointer and be
                // indistinguishable from "no correlation supplied".
                next_modify_prop_tag: AtomicUsize::new(1),
                #[cfg(feature = "channel")]
                modify_prop_waiters: DashMap::new(),
            };

            Ok(SolClient {
                inner: Box::pin(inner),
            })
        }
    }

    pub fn connect(&mut self, props: SessionProps) -> bool {
        // Clean up any existing session before creating a new one.
        // This prevents the old session's background cleanup from
        // interfering with the new session's channels. (Issue #6)
        self.destroy_session();

        let mut session_props = props.to_c();
        let session_props_ptr: rsolace_sys::solClient_propertyArray_pt = session_props.as_mut_ptr();

        // Use stable pointer from Pin<Box> - this is guaranteed never to move
        let user_p: *mut c_void = self.inner_mut() as *mut _ as *mut c_void;
        tracing::debug!("connect user_p: {:?}", user_p);

        unsafe extern "C" fn message_receive_callback(
            _opaque_session_p: rsolace_sys::solClient_opaqueSession_pt,
            msg_p: rsolace_sys::solClient_opaqueMsg_pt,
            user_p: *mut std::ffi::c_void,
        ) -> rsolace_sys::solClient_rxMsgCallback_returnCode_t {
            let solmsg = SolMsg::from_ptr(msg_p);
            match solmsg {
                Ok(msg) => {
                    let self_ref: &SolClientInner = &*(user_p as *const SolClientInner);
                    tracing::debug!("user_p: {:?}", user_p);
                    #[cfg(feature = "channel")]
                    {
                        if msg.is_reply() {
                            let corr_id = msg.get_correlation_id().unwrap();
                            tracing::debug!("resp msg corrid: {}", corr_id);
                            let topic = reply_topic(&msg);
                            if let Some((_corrid, sender)) =
                                self_ref.request_reply_map.remove(&corr_id)
                            {
                                log_reply_send(sender.send(msg).map(|_| true), &corr_id, &topic);
                            } else if let Some((_corrid, sender)) =
                                self_ref.async_request_reply_map.remove(&corr_id)
                            {
                                // For async sender, we need to use try_send (non-blocking)
                                // since this callback cannot be async
                                log_reply_send(sender.try_send(msg), &corr_id, &topic);
                            }
                        } else {
                            match msg.get_reply_to() {
                                Ok(reply_to) => {
                                    tracing::debug!("msg reply to: {:?}", reply_to);
                                    if let Err(e) = self_ref.request_sender.send(msg) {
                                        tracing::error!("send request msg to channel error: {}", e);
                                    }
                                }
                                Err(_e) => {
                                    if msg.is_p2p() {
                                        if let Err(e) = self_ref.p2p_sender.send(msg) {
                                            tracing::error!("send p2p msg to channel error: {}", e);
                                        }
                                    } else if let Err(e) = self_ref.msg_sender.send(msg) {
                                        tracing::error!("send msg to channel error: {}", e);
                                    }
                                }
                            }
                        }
                    }
                    #[cfg(feature = "raw")]
                    {
                        if let Some(cb) = self_ref.rx_msg_callback {
                            cb(self_ref, msg);
                        } else {
                            msg.dump(true);
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("msg from ptr error: {}", e);
                }
            }
            rsolace_sys::solClient_rxMsgCallback_returnCode_SOLCLIENT_CALLBACK_TAKE_MSG
        }

        unsafe extern "C" fn event_receive_callback(
            _opaque_session_p: rsolace_sys::solClient_opaqueSession_pt,
            event_info_p: rsolace_sys::solClient_session_eventCallbackInfo_pt,
            user_p: *mut std::ffi::c_void,
        ) {
            let event = SolEvent::from_ptr(event_info_p);
            match event {
                Ok(event) => {
                    let self_ref: &SolClientInner = &*(user_p as *const SolClientInner);
                    #[cfg(feature = "raw")]
                    {
                        if let Some(cb) = self_ref.rx_event_callback {
                            cb(self_ref, event.clone())
                        } else {
                            tracing::info!(
                                "event: {}, response code: {}, info: {}",
                                event.get_session_event_string(),
                                event.response_code,
                                event.info
                            );
                        }
                    }
                    #[cfg(feature = "channel")]
                    {
                        // Dispatch ModifyPropOk / ModifyPropFail to any
                        // in-flight modify_client_info waiter keyed by the
                        // correlation tag we supplied. Always still forward
                        // the event downstream so observers on the public
                        // event channel can see modify-prop outcomes too.
                        if matches!(
                            event.session_event,
                            SolClientSessionEvent::ModifyPropOk
                                | SolClientSessionEvent::ModifyPropFail
                        ) {
                            if let Some(tag) = event.correlation_tag {
                                if let Some((_tag, sender)) =
                                    self_ref.modify_prop_waiters.remove(&tag)
                                {
                                    // bounded(1): try_send avoids any
                                    // possibility of blocking the C API
                                    // context thread if the waiter has gone
                                    // away.
                                    if let Err(e) = sender.try_send(event.session_event) {
                                        tracing::error!(
                                            "modify_client_info waiter try_send error: {:?}",
                                            e
                                        );
                                    }
                                }
                            }
                        }
                        if let Err(e) = self_ref.event_sender.send(event) {
                            tracing::error!("send event to channel error: {}", e);
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("event from ptr error: {}", e);
                }
            }
        }

        self.inner_mut().session_func_info = Some(SolClientFuncInfo {
            rxInfo: SolClientRxCallbackInfo {
                callback_p: None,
                // user_p: user_p as i32,
                user_p,
            },
            eventInfo: SolClinetEventCallbackInfo {
                callback_p: Some(event_receive_callback),
                // user_p: user_p as i32,
                user_p,
            },
            rxMsgInfo: SolClientRxMsgCallbackInfo {
                callback_p: Some(message_receive_callback),
                // user_p: user_p as i32,
                user_p,
            },
        });
        let session_func_info = Some(rsolace_sys::solClient_session_createFuncInfo_t {
            rxMsgInfo: rsolace_sys::solClient_session_createRxMsgCallbackFuncInfo_t {
                callback_p: Some(message_receive_callback),
                user_p,
            },
            eventInfo: rsolace_sys::solClient_session_createEventCallbackFuncInfo_t {
                callback_p: Some(event_receive_callback),
                user_p,
            },
            rxInfo: rsolace_sys::solClient_session_createRxCallbackFuncInfo {
                callback_p: null_mut(),
                user_p,
            },
        });
        let session_func_info_ptr: *mut rsolace_sys::solClient_session_createFuncInfo_t =
            &mut session_func_info.unwrap();
        // &mut (rsolace_sys::solClient_session_createFuncInfo_t::from(self.session_func_info.unwrap()));
        let mut session_p: rsolace_sys::solClient_opaqueSession_pt = null_mut();
        unsafe {
            rsolace_sys::solClient_session_create(
                session_props_ptr,
                self.inner().context_p,
                &mut session_p,
                session_func_info_ptr,
                std::mem::size_of::<rsolace_sys::solClient_session_createFuncInfo>(),
            );
            // self.inner_mut().session_p = session_p as i32;
            self.inner_mut().session_p = session_p;
            let rt_code = rsolace_sys::solClient_session_connect(self.inner().session_p);
            rt_code == (SolClientReturnCode::Ok as i32)
        }
    }

    pub fn disconnect(&self) {
        let user_p: *const c_void = self.inner() as *const _ as *const c_void;
        tracing::debug!("disconnect const user_p: {:?}", user_p);
        unsafe {
            // if self.inner().session_p != 0 {
            if !self.inner().session_p.is_null() {
                // Just disconnect the session - destroy will be handled in Drop
                rsolace_sys::solClient_session_disconnect(self.inner().session_p);
            }
        }
    }

    #[cfg(feature = "raw")]
    pub fn set_rx_msg_callback(&mut self, func: fn(&mut SolClientInner, SolMsg)) {
        self.inner_mut().rx_msg_callback = Some(func);
    }

    #[cfg(feature = "raw")]
    pub fn set_rx_event_callback(&mut self, func: fn(&mut SolClientInner, SolEvent)) {
        self.inner_mut().rx_event_callback = Some(func);
    }

    #[cfg(feature = "channel")]
    pub fn get_msg_receiver(&self) -> Receiver<SolMsg> {
        self.inner().msg_receiver.clone()
    }

    #[cfg(feature = "channel")]
    pub fn get_request_receiver(&self) -> Receiver<SolMsg> {
        self.inner().request_receiver.clone()
    }

    #[cfg(feature = "channel")]
    pub fn get_p2p_receiver(&self) -> Receiver<SolMsg> {
        self.inner().p2p_receiver.clone()
    }

    #[cfg(feature = "channel")]
    pub fn get_event_receiver(&self) -> Receiver<SolEvent> {
        self.inner().event_receiver.clone()
    }

    // Async channel support with kanal
    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub fn get_async_msg_receiver(&self) -> AsyncReceiver<SolMsg> {
        self.inner().msg_receiver.as_async().clone()
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub fn get_async_request_receiver(&self) -> AsyncReceiver<SolMsg> {
        self.inner().request_receiver.as_async().clone()
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub fn get_async_p2p_receiver(&self) -> AsyncReceiver<SolMsg> {
        self.inner().p2p_receiver.as_async().clone()
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub fn get_async_event_receiver(&self) -> AsyncReceiver<SolEvent> {
        self.inner().event_receiver.as_async().clone()
    }

    pub fn subscribe(&self, topic: &str) -> SolClientReturnCode {
        let topic = CString::new(topic).unwrap();
        unsafe {
            let rt_code = rsolace_sys::solClient_session_topicSubscribe(
                self.inner().session_p,
                topic.as_ptr(),
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    pub fn unsubscribe(&self, topic: &str) -> SolClientReturnCode {
        let topic = CString::new(topic).unwrap();
        unsafe {
            let rt_code = rsolace_sys::solClient_session_topicUnsubscribe(
                self.inner().session_p,
                topic.as_ptr(),
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    pub fn subscribe_ext(&self, topic: &str, flag: SolClientSubscribeFlags) -> SolClientReturnCode {
        let user_p: *const c_void = self.inner() as *const _ as *const c_void;
        tracing::debug!("subscribe const user_p: {:?}", user_p);
        let topic = CString::new(topic).unwrap();
        unsafe {
            let rt_code = rsolace_sys::solClient_session_topicSubscribeExt(
                self.inner().session_p,
                flag as rsolace_sys::solClient_subscribeFlags_t,
                topic.as_ptr(),
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    pub fn unsubscribe_ext(
        &self,
        topic: &str,
        flag: SolClientSubscribeFlags,
    ) -> SolClientReturnCode {
        let topic = CString::new(topic).unwrap();
        unsafe {
            let rt_code = rsolace_sys::solClient_session_topicUnsubscribeExt(
                self.inner().session_p,
                flag as rsolace_sys::solClient_subscribeFlags_t,
                topic.as_ptr(),
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    /// Returns the SDK's boolean capability check for the connected session.
    /// For numeric capabilities such as `MaxGuaranteedMsgSize`, this only
    /// checks whether the capability is set. Use `solClient_session_getCapability`
    /// in the C API to read the actual limit.
    pub fn is_capable(&self, capability: SolClientSessionCapability) -> bool {
        unsafe {
            !self.inner().session_p.is_null()
                && rsolace_sys::solClient_session_isCapable(
                    self.inner().session_p,
                    capability.as_ptr(),
                ) != 0
        }
    }

    fn validate_on_behalf_subscribe_flag(flag: SolClientSubscribeFlags) -> bool {
        matches!(
            flag,
            SolClientSubscribeFlags::WaitForConfirm | SolClientSubscribeFlags::RequestConfirm
        )
    }

    /// Add a Topic subscription on behalf of another client by client name.
    ///
    /// This wraps `solClient_session_endpointTopicSubscribe()` with
    /// `SOLCLIENT_ENDPOINT_PROP_CLIENT_NAME`. Subscriptions added this way are
    /// owned by the target client Session and are not reapplied from this
    /// Session's subscription cache after reconnect. When using
    /// `RequestConfirm`, pass a non-zero `correlation_tag` to identify the
    /// asynchronous confirmation event. Call
    /// `is_capable(SolClientSessionCapability::SubscriptionManager)`
    /// first if the caller wants a
    /// local capability check before issuing the request.
    pub fn endpoint_subscribe(
        &self,
        client_name: &str,
        flag: SolClientSubscribeFlags,
        topic: &str,
        correlation_tag: Option<usize>,
    ) -> SolClientReturnCode {
        if !Self::validate_on_behalf_subscribe_flag(flag) {
            return SolClientReturnCode::Fail;
        }

        let client_name = match CString::new(client_name) {
            Ok(client_name) => client_name,
            Err(_) => return SolClientReturnCode::Fail,
        };
        let topic = match CString::new(topic) {
            Ok(topic) => topic,
            Err(_) => return SolClientReturnCode::Fail,
        };
        let mut endpoint_props: [*const c_char; 5] = [
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_ID.as_ptr() as *const c_char,
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_CLIENT_NAME.as_ptr() as *const c_char,
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_NAME.as_ptr() as *const c_char,
            client_name.as_ptr(),
            null(),
        ];
        let correlation_tag = correlation_tag.map_or(null_mut(), |tag| tag as *mut c_void);

        unsafe {
            let rt_code = rsolace_sys::solClient_session_endpointTopicSubscribe(
                endpoint_props.as_mut_ptr(),
                self.inner().session_p,
                flag as rsolace_sys::solClient_subscribeFlags_t,
                topic.as_ptr(),
                correlation_tag,
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    /// Remove a Topic subscription previously added on behalf of another client.
    ///
    /// This wraps `solClient_session_endpointTopicUnsubscribe()` with
    /// `SOLCLIENT_ENDPOINT_PROP_CLIENT_NAME`. When using `RequestConfirm`,
    /// pass a non-zero `correlation_tag` to identify the asynchronous
    /// confirmation event. Call `is_capable(SolClientSessionCapability::SubscriptionManager)`
    /// first
    /// if the caller wants a local capability check before issuing the request.
    pub fn endpoint_unsubscribe(
        &self,
        client_name: &str,
        flag: SolClientSubscribeFlags,
        topic: &str,
        correlation_tag: Option<usize>,
    ) -> SolClientReturnCode {
        if !Self::validate_on_behalf_subscribe_flag(flag) {
            return SolClientReturnCode::Fail;
        }

        let client_name = match CString::new(client_name) {
            Ok(client_name) => client_name,
            Err(_) => return SolClientReturnCode::Fail,
        };
        let topic = match CString::new(topic) {
            Ok(topic) => topic,
            Err(_) => return SolClientReturnCode::Fail,
        };
        let mut endpoint_props: [*const c_char; 5] = [
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_ID.as_ptr() as *const c_char,
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_CLIENT_NAME.as_ptr() as *const c_char,
            rsolace_sys::SOLCLIENT_ENDPOINT_PROP_NAME.as_ptr() as *const c_char,
            client_name.as_ptr(),
            null(),
        ];
        let correlation_tag = correlation_tag.map_or(null_mut(), |tag| tag as *mut c_void);

        unsafe {
            let rt_code = rsolace_sys::solClient_session_endpointTopicUnsubscribe(
                endpoint_props.as_mut_ptr(),
                self.inner().session_p,
                flag as rsolace_sys::solClient_subscribeFlags_t,
                topic.as_ptr(),
                correlation_tag,
            );
            SolClientReturnCode::from_i32(rt_code).unwrap()
        }
    }

    /// Topic-first convenience wrapper for [`Self::endpoint_subscribe`].
    pub fn subscribe_for_client(
        &self,
        topic: &str,
        client_name: &str,
        flag: SolClientSubscribeFlags,
        correlation_tag: Option<usize>,
    ) -> SolClientReturnCode {
        self.endpoint_subscribe(client_name, flag, topic, correlation_tag)
    }

    /// Topic-first convenience wrapper for [`Self::endpoint_unsubscribe`].
    pub fn unsubscribe_for_client(
        &self,
        topic: &str,
        client_name: &str,
        flag: SolClientSubscribeFlags,
        correlation_tag: Option<usize>,
    ) -> SolClientReturnCode {
        self.endpoint_unsubscribe(client_name, flag, topic, correlation_tag)
    }

    pub fn send_msg(&self, msg: &SolMsg) -> SolClientReturnCode {
        let rt_code = unsafe {
            rsolace_sys::solClient_session_sendMsg(self.inner().session_p, msg.get_ptr())
        };
        SolClientReturnCode::from_i32(rt_code).unwrap()
    }

    /// Sends the messages with one `solClient_session_sendMultipleMsg` call. Prefer
    /// [`Self::send_multiple_msg_written`], which also reports how many were accepted.
    ///
    /// More than [`SEND_MULTIPLE_LIMIT`] messages are refused with `Fail` (nothing sent).
    pub fn send_multiple_msg(&self, msgs: &[&SolMsg]) -> SolClientReturnCode {
        self.send_multiple_msg_written(msgs).0
    }

    /// Sends up to [`SEND_MULTIPLE_LIMIT`] messages with one
    /// `solClient_session_sendMultipleMsg` call and returns the return code together with
    /// the number of messages the API accepted (`numberOfMessagesWritten`).
    ///
    /// The accepted messages are always a prefix of `msgs`. The count equals `msgs.len()`
    /// when the code is `Ok`; on any other code (`WouldBlock`, `NotReady`, `Fail`) part of
    /// the slice may have been written, and only `msgs[written..]` must be resent or
    /// dropped by the caller.
    ///
    /// An empty slice returns `(Ok, 0)` and more than [`SEND_MULTIPLE_LIMIT`] messages
    /// return `(Fail, 0)`; neither calls the API. The messages stay owned by the caller and
    /// are freed when the `SolMsg`s are dropped.
    pub fn send_multiple_msg_written(&self, msgs: &[&SolMsg]) -> (SolClientReturnCode, usize) {
        if msgs.is_empty() {
            return (SolClientReturnCode::Ok, 0);
        }
        if msgs.len() > SEND_MULTIPLE_LIMIT {
            return (SolClientReturnCode::Fail, 0);
        }
        let mut arr_msg: [rsolace_sys::solClient_opaqueMsg_pt; SEND_MULTIPLE_LIMIT] =
            [null_mut(); SEND_MULTIPLE_LIMIT];
        for (slot, msg) in arr_msg.iter_mut().zip(msgs) {
            *slot = msg.get_ptr();
        }
        let mut written: rsolace_sys::solClient_uint32_t = 0;
        // SAFETY: the first `msgs.len()` (<= SEND_MULTIPLE_LIMIT) entries of `arr_msg` are
        // valid message pointers borrowed from `msgs` for the duration of the call; the API
        // copies what it sends and does not keep the pointers.
        let rt_code = unsafe {
            rsolace_sys::solClient_session_sendMultipleMsg(
                self.inner().session_p,
                arr_msg.as_mut_ptr(),
                msgs.len() as rsolace_sys::solClient_uint32_t,
                &mut written,
            )
        };
        let code = SolClientReturnCode::from_i32(rt_code).unwrap_or(SolClientReturnCode::Fail);
        // Never report more than was offered (the API guarantees it; keep slicing safe).
        (code, (written as usize).min(msgs.len()))
    }

    fn send_request_unsafe_part(
        &self,
        msg: &SolMsg,
        timeout: u32,
    ) -> (SolClientReturnCode, rsolace_sys::solClient_opaqueMsg_pt) {
        let mut reply_msg_pt: rsolace_sys::solClient_opaqueMsg_pt = null_mut();
        let rt_code = unsafe {
            rsolace_sys::solClient_session_sendRequest(
                self.inner().session_p,
                msg.get_ptr(),
                &mut reply_msg_pt,
                timeout,
            )
        };
        (
            SolClientReturnCode::from_i32(rt_code).unwrap(),
            reply_msg_pt,
        )
    }

    pub fn get_last_error_info(&self) -> Option<ErrorInfo> {
        let error_info_ptr = unsafe { rsolace_sys::solClient_getLastErrorInfo() };
        let error_info = ErrorInfo::from_error_info_ptr(error_info_ptr);
        unsafe { rsolace_sys::solClient_resetLastErrorInfo() };
        error_info
    }

    #[cfg(feature = "raw")]
    pub fn send_request(&self, msg: &SolMsg, timeout: u32) -> Result<SolMsg, SolClientError> {
        let (rt_code, reply_msg_pt) = self.send_request_unsafe_part(msg, timeout);

        ensure!(
            (timeout > 0 && rt_code == SolClientReturnCode::Ok)
                || (timeout == 0 && rt_code == SolClientReturnCode::InProgress),
            SendRequestSnafu {
                topic: msg.get_topic().context(SolMsgSnafu)?,
                code: rt_code,
                error: self.get_last_error_info().unwrap(),
            }
        );
        // check reply msg when non block
        Ok(SolMsg::from_ptr(reply_msg_pt).unwrap())
    }

    #[cfg(feature = "channel")]
    pub fn send_request(
        &self,
        msg: &SolMsg,
        timeout: u32,
    ) -> Result<Receiver<SolMsg>, SolClientError> {
        // tracing::debug!("send request with channel, corrid: {}", corrid);
        let (s, r) = bounded(1);
        // tracing::debug!(
        //     "send request with channel, corrid: {}, insert to map",
        //     corrid
        // );
        // let reply_msg_pt: rsolace_sys::solClient_opaqueMsg_pt = null_mut();
        if timeout == 0 {
            let corrid = msg.get_correlation_id().unwrap_or("c0".into());
            {
                self.inner().request_reply_map.insert(corrid.clone(), s);
            }
            // tracing::debug!("send request with channel insert to map done");
            let (rt_code, _) = self.send_request_unsafe_part(msg, timeout);
            if rt_code != SolClientReturnCode::InProgress {
                self.inner().request_reply_map.remove(&corrid);
            }
            ensure!(
                rt_code == SolClientReturnCode::InProgress,
                SendRequestSnafu {
                    topic: msg.get_topic().context(SolMsgSnafu)?,
                    code: rt_code,
                    error: self.get_last_error_info().unwrap(),
                }
            );
        } else {
            let (rt_code, reply_msg_pt) = self.send_request_unsafe_part(msg, timeout);
            ensure!(
                rt_code == SolClientReturnCode::Ok,
                SendRequestSnafu {
                    topic: msg.get_topic().context(SolMsgSnafu)?,
                    code: rt_code,
                    error: self.get_last_error_info().unwrap(),
                }
            );
            if rt_code == SolClientReturnCode::Ok {
                s.send(unsafe { SolMsg::from_ptr(reply_msg_pt).unwrap() })
                    .unwrap();
            }
        }
        Ok(r)
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub fn send_request_async_receiver(
        &self,
        msg: &SolMsg,
    ) -> Result<AsyncReceiver<SolMsg>, SolClientError> {
        // let user_p: *const c_void = self.inner() as *const _ as *const c_void;
        // tracing::debug!("send_request_async_receiver const user_p: {:?}", user_p);
        // For async implementation, we'll use kanal's async bounded channel
        let (s, r) = bounded_async(1);

        let corrid = msg.get_correlation_id().unwrap_or("c0".into());
        // Store async sender directly in the map
        {
            self.inner()
                .async_request_reply_map
                .insert(corrid.clone(), s);
        }
        let (rt_code, _) = self.send_request_unsafe_part(msg, 0);
        if rt_code != SolClientReturnCode::InProgress {
            self.inner().async_request_reply_map.remove(&corrid);
        }
        ensure!(
            rt_code == SolClientReturnCode::InProgress,
            SendRequestSnafu {
                topic: msg.get_topic().context(SolMsgSnafu)?,
                code: rt_code,
                error: self.get_last_error_info().unwrap(),
            }
        );
        Ok(r)
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    pub async fn send_request_async(&self, msg: &SolMsg) -> Result<SolMsg, SolClientError> {
        let topic = msg.get_topic().context(SolMsgSnafu)?;
        let receiver = self.send_request_async_receiver(msg)?;
        receiver
            .recv()
            .await
            .map_err(|_| SolClientError::SendRequest {
                topic: topic,
                code: SolClientReturnCode::Fail,
                error: self.get_last_error_info().unwrap_or_else(|| {
                    use crate::types::{ErrorInfo, SolClientSubCodeOrRaw};
                    ErrorInfo {
                        sub_code: SolClientSubCodeOrRaw::Raw(
                            SolClientReturnCode::Fail as rsolace_sys::solClient_subCode,
                        ),
                        error_str: "Response timeout or channel closed".to_string(),
                    }
                }),
            })
    }

    pub fn send_cache_request(
        &self,
        topic: &str,
        request_id: u64,
        props: CacheSessionProps,
        flags: SolClientCacheRequestFlags,
    ) -> Result<(), SolClientError> {
        let topic_c = topic.to_cstring();
        let cache_session_props_arr = props.to_c();
        let cache_session_props_ptr: *const *const c_char = cache_session_props_arr.as_ptr();
        let mut cache_session_ptr: rsolace_sys::solClient_opaqueCacheSession_pt = null_mut();
        let r = unsafe {
            rsolace_sys::solClient_session_createCacheSession(
                cache_session_props_ptr,
                self.inner().session_p,
                &mut cache_session_ptr,
            )
        };
        let res = SolClientReturnCode::from_i32(r).unwrap();
        ensure!(
            res == SolClientReturnCode::Ok,
            SendCacheRequestSnafu {
                topic: topic.to_string(),
                request_id,
                code: res,
                error: self.get_last_error_info().unwrap(),
            }
        );
        let callback_p: Option<
            unsafe extern "C" fn(
                *mut std::ffi::c_void,
                *mut rsolace_sys::solCache_eventCallbackInfo,
                *mut std::ffi::c_void,
            ),
        > = None;
        let rt_code = unsafe {
            rsolace_sys::solClient_cacheSession_sendCacheRequest(
                cache_session_ptr,
                topic_c.as_ptr(),
                request_id,
                callback_p,
                self.inner().session_p,
                flags as rsolace_sys::solClient_cacheRequestFlags_t,
                SolClientSubscribeFlags::RequestConfirm as rsolace_sys::solClient_subscribeFlags_t,
            )
        };
        let rt_code = SolClientReturnCode::from_i32(rt_code).unwrap();
        unsafe {
            rsolace_sys::solClient_cacheSession_destroy(&mut cache_session_ptr);
        }
        ensure!(
            rt_code == SolClientReturnCode::Ok,
            SendCacheRequestSnafu {
                topic: topic.to_string(),
                request_id,
                code: rt_code,
                error: self.get_last_error_info().unwrap(),
            }
        );
        Ok(())
    }

    pub fn send_reply(&self, rx_msg: &SolMsg, reply_msg: &SolMsg) -> SolClientReturnCode {
        let rt_code = unsafe {
            rsolace_sys::solClient_session_sendReply(
                self.inner().session_p,
                rx_msg.get_ptr(),
                reply_msg.get_ptr(),
            )
        };
        SolClientReturnCode::from_i32(rt_code).unwrap()
    }

    /// Modify the `APPLICATION_DESCRIPTION` and/or `CLIENT_NAME` of the
    /// current Session and synchronously wait for the broker confirmation.
    ///
    /// Internally this issues the modify in the C API's non-blocking
    /// mode (no `SOLCLIENT_MODIFYPROP_FLAGS_WAITFORCONFIRM`) with a
    /// per-call correlation tag, then awaits the matching
    /// `SOLCLIENT_SESSION_EVENT_MODIFYPROP_OK` /
    /// `SOLCLIENT_SESSION_EVENT_MODIFYPROP_FAIL` event before returning.
    ///
    /// The previous implementation used `WAITFORCONFIRM`, which the C API
    /// would consume internally: the public event callback never saw the
    /// MODIFYPROP_OK event, and the call returned as soon as the broker
    /// acknowledged receipt of the modify request, not when the in-API
    /// P2P-subscription migration had finished. That left a race window
    /// (~0-3 s) where the next `send_request` could time out because the
    /// new client name's reply-to subscription wasn't yet active.
    /// See <https://github.com/Yvictor/rsolace/issues/8>.
    ///
    /// Returns `SolClientReturnCode::Ok` on `ModifyPropOk`,
    /// `SolClientReturnCode::Fail` on `ModifyPropFail` or on internal
    /// timeout, and the C API's return code on any synchronous failure
    /// (e.g. the call was rejected before being dispatched).
    ///
    /// # Threading
    ///
    /// This call MUST NOT be invoked from within the Solace API context
    /// thread itself (e.g. from inside a message or event callback);
    /// doing so would deadlock because the event callback delivering the
    /// confirmation runs on that same context thread. rsolace's normal
    /// calling pattern (application thread / tokio runtime) is fine.
    pub fn modify_client_info(
        &mut self,
        app_description: Option<&str>,
        client_name: Option<&str>,
    ) -> SolClientReturnCode {
        // Keep the CStrings alive for the duration of the C call: the
        // raw pointers we hand to the C API are only valid while these
        // owners are in scope.
        let app_desc_c = app_description.map(|s| CString::new(s).unwrap());
        let client_name_c = client_name.map(|s| CString::new(s).unwrap());

        let mut client_info_props = Vec::<*const c_char>::new();

        if let Some(ref app_desc) = app_desc_c {
            client_info_props.push(
                rsolace_sys::SOLCLIENT_SESSION_PROP_APPLICATION_DESCRIPTION.as_ptr()
                    as *const c_char,
            );
            client_info_props.push(app_desc.as_ptr());
        }

        if let Some(ref name) = client_name_c {
            client_info_props
                .push(rsolace_sys::SOLCLIENT_SESSION_PROP_CLIENT_NAME.as_ptr() as *const c_char);
            client_info_props.push(name.as_ptr());
        }
        if client_info_props.is_empty() {
            return SolClientReturnCode::NotFound;
        }
        client_info_props.push(std::ptr::null());

        // Without the `channel` feature there is no waiter-map mechanism;
        // fall back to the previous blocking behaviour. Consumers without
        // the channel feature don't get the race fix, but they also
        // don't have the infrastructure for the async path.
        #[cfg(not(feature = "channel"))]
        {
            let rt_code = unsafe {
                rsolace_sys::solClient_session_modifyClientInfo(
                    self.inner().session_p,
                    client_info_props.as_mut_ptr(),
                    rsolace_sys::SOLCLIENT_MODIFYPROP_FLAGS_WAITFORCONFIRM,
                    std::ptr::null_mut(),
                )
            };
            return SolClientReturnCode::from_i32(rt_code).unwrap();
        }

        #[cfg(feature = "channel")]
        {
            // Allocate a unique correlation tag and register a one-shot
            // waiter BEFORE issuing the C call, so we never race the
            // event callback that may fire as soon as the call returns.
            let tag = self
                .inner()
                .next_modify_prop_tag
                .fetch_add(1, Ordering::Relaxed);
            let (sender, receiver) = bounded::<SolClientSessionEvent>(1);
            self.inner().modify_prop_waiters.insert(tag, sender);

            let rt_code = unsafe {
                rsolace_sys::solClient_session_modifyClientInfo(
                    self.inner().session_p,
                    client_info_props.as_mut_ptr(),
                    // Non-blocking mode: the C API will deliver the
                    // outcome via SOLCLIENT_SESSION_EVENT_MODIFYPROP_OK /
                    // MODIFYPROP_FAIL with our `correlation_p` returned
                    // verbatim. With WAITFORCONFIRM set, the C API would
                    // consume the confirmation internally and our event
                    // callback would never see it.
                    0,
                    tag as *mut c_void,
                )
            };
            let rt_code = SolClientReturnCode::from_i32(rt_code).unwrap();

            // The C API may return either OK or IN_PROGRESS to indicate
            // "request was queued, async confirmation will follow".
            // Anything else is a synchronous failure (e.g. NOT_READY,
            // WOULD_BLOCK, FAIL), so no event will arrive and we do not wait.
            if rt_code != SolClientReturnCode::Ok && rt_code != SolClientReturnCode::InProgress {
                self.inner().modify_prop_waiters.remove(&tag);
                return rt_code;
            }

            // Block until the matching MODIFYPROP_OK / _FAIL event fires
            // on the context thread, or we hit the documented Solace
            // default modify-prop timeout.
            let result =
                receiver.recv_timeout(Duration::from_millis(MODIFY_CLIENT_INFO_TIMEOUT_MS));
            // Ensure the waiter entry is gone on every path (timeout,
            // success, channel-closed). Drop is normally enough, but
            // belt-and-braces against the channel being resolved twice.
            self.inner().modify_prop_waiters.remove(&tag);

            match result {
                Ok(SolClientSessionEvent::ModifyPropOk) => SolClientReturnCode::Ok,
                Ok(SolClientSessionEvent::ModifyPropFail) => {
                    tracing::warn!(
                        "modify_client_info: broker returned MODIFYPROP_FAIL (tag={})",
                        tag
                    );
                    SolClientReturnCode::Fail
                }
                Ok(other) => {
                    // Should never happen: only OK/FAIL are dispatched.
                    tracing::error!(
                        "modify_client_info: unexpected event variant {:?} (tag={})",
                        other,
                        tag
                    );
                    SolClientReturnCode::Fail
                }
                Err(e) => {
                    tracing::warn!(
                        "modify_client_info: timed out or channel closed waiting for MODIFYPROP confirmation (tag={}, err={:?})",
                        tag,
                        e
                    );
                    SolClientReturnCode::Fail
                }
            }
        }
    }

    pub fn get_ptr(&self) -> *const c_void {
        self.inner() as *const _ as *const c_void
    }

    /// Convert to a thread-safe shared client wrapped in Arc.
    ///
    /// Use this for multi-threaded scenarios where multiple threads
    /// need to share access to the same client.
    ///
    /// # Example
    /// ```ignore
    /// let client = SolClient::new(SolClientLogLevel::Notice)?.into_shared();
    /// let client2 = client.clone();
    /// std::thread::spawn(move || {
    ///     client2.send_msg(&msg);
    /// });
    /// ```
    pub fn into_shared(self) -> Arc<Self> {
        Arc::new(self)
    }
}

impl Drop for SolClient {
    fn drop(&mut self) {
        self.destroy_session();

        let mut context_p = self.inner().context_p;
        unsafe {
            rsolace_sys::solClient_context_destroy(&mut context_p);
            rsolace_sys::solClient_cleanup();
        }
        tracing::debug!("solace client dropped");
    }
}

// SAFETY: SolClient is Send + Sync because:
// 1. Solace C API guarantees that Session operations are thread-safe
//    (see: https://docs.solace.com/API/API-Developer-Guide/Thread-Safety.htm)
// 2. Internal state uses thread-safe types (DashMap, kanal::Sender/Receiver)
// 3. Pin<Box<SolClientInner>> ensures the callback user_p pointer remains valid
//    even after SolClient is moved to another thread
//
// For multi-threaded usage, wrap in Arc<SolClient>:
// ```
// let client = Arc::new(SolClient::new(SolClientLogLevel::Notice)?);
// let client2 = client.clone();
// std::thread::spawn(move || {
//     client2.send_msg(&msg);
// });
// ```
unsafe impl Send for SolClient {}
unsafe impl Sync for SolClient {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_subscriptions_reject_invalid_inputs_offline() {
        use SolClientSubscribeFlags::{LocalDispatchOnly, RequestConfirm, WaitForConfirm};

        let client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        assert!(!client.is_capable(SolClientSessionCapability::SubscriptionManager));
        for (name, flag, topic, tag) in [
            ("client", LocalDispatchOnly, "topic", None),
            ("cli\0ent", RequestConfirm, "topic", Some(17)),
            ("client", WaitForConfirm, "to\0pic", None),
        ] {
            for call in [
                SolClient::endpoint_subscribe,
                SolClient::endpoint_unsubscribe,
            ] {
                assert_eq!(
                    call(&client, name, flag, topic, tag),
                    SolClientReturnCode::Fail
                );
            }
            for call in [
                SolClient::subscribe_for_client,
                SolClient::unsubscribe_for_client,
            ] {
                assert_eq!(
                    call(&client, topic, name, flag, tag),
                    SolClientReturnCode::Fail
                );
            }
        }
    }

    #[test]
    fn test_destroy_session_on_null_session() {
        let mut client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        // session_p starts null — destroy_session should be a no-op
        client.destroy_session();
    }

    #[test]
    fn test_destroy_session_idempotent() {
        let mut client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        client.destroy_session();
        client.destroy_session();
        // No panic or double-free
    }

    #[test]
    fn test_double_disconnect() {
        let client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        client.disconnect();
        client.disconnect();
        // No panic — disconnect on null session is safe
    }

    #[cfg(feature = "channel")]
    #[test]
    fn test_channels_persist_after_destroy() {
        let mut client = SolClient::new(SolClientLogLevel::Notice).unwrap();

        let msg_recv = client.get_msg_receiver();
        let event_recv = client.get_event_receiver();
        let p2p_recv = client.get_p2p_receiver();
        let request_recv = client.get_request_receiver();

        client.destroy_session();

        // Senders should still be open — channels are created in new(), not connect()
        let msg = SolMsg::new().unwrap();
        assert!(client.inner().msg_sender.send(msg).is_ok());

        let event = SolEvent::new(
            crate::types::SolClientSessionEvent::UpNotice,
            0,
            "test",
        );
        assert!(client.inner().event_sender.send(event).is_ok());

        // Receivers should get the messages we just sent
        assert!(msg_recv.try_recv().is_ok());
        assert!(event_recv.try_recv().is_ok());

        // All receivers are still valid (not closed)
        drop(p2p_recv);
        drop(request_recv);
    }

    #[test]
    fn test_drop_after_disconnect() {
        let client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        client.disconnect();
        drop(client);
        // No double-free or panic
    }

    #[test]
    fn test_connect_twice_without_disconnect() {
        let mut client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        // First connect with unreachable host — session is created but connect fails
        let props1 = SessionProps::default()
            .host("tcp://127.0.0.1:1")
            .vpn("default")
            .username("test")
            .password("test")
            .connect_timeout_ms(100)
            .connect_retries(0);
        let _ = client.connect(props1);
        // Second connect — destroy_session() at start should clean up the first
        let props2 = SessionProps::default()
            .host("tcp://127.0.0.1:1")
            .vpn("default")
            .username("test")
            .password("test")
            .connect_timeout_ms(100)
            .connect_retries(0);
        let _ = client.connect(props2);
        // No panic, no leak, no double-free
    }

    #[cfg(feature = "channel")]
    #[test]
    fn test_request_reply_map_cleared_on_destroy() {
        let mut client = SolClient::new(SolClientLogLevel::Notice).unwrap();

        // Insert a dummy entry into request_reply_map
        let (s, _r) = kanal::bounded(1);
        client
            .inner()
            .request_reply_map
            .insert("test-corr-id".to_string(), s);
        assert!(!client.inner().request_reply_map.is_empty());

        client.destroy_session();

        assert!(client.inner().request_reply_map.is_empty());
    }

    #[cfg(feature = "channel")]
    #[derive(Clone, Default)]
    struct LogBuf(Arc<std::sync::Mutex<Vec<u8>>>);

    #[cfg(feature = "channel")]
    impl std::io::Write for LogBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[cfg(feature = "channel")]
    fn capture_logs<R>(f: impl FnOnce() -> R) -> (R, String) {
        let buf = LogBuf::default();
        let writer = buf.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let r = tracing::subscriber::with_default(subscriber, f);
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        (r, out)
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    #[test]
    fn test_late_reply_after_receiver_dropped_warns_with_topic() {
        let _client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        let (s, r) = bounded_async(1);
        drop(r); // requester timed out and dropped its receiver
        let mut reply = SolMsg::new().unwrap();
        reply.set_reply_topic("api/v1/data/kbars");
        let topic = reply_topic(&reply);
        assert_eq!(topic, "api/v1/data/kbars");
        let (delivered, log) = capture_logs(|| log_reply_send(s.try_send(reply), "c7", &topic));
        assert!(!delivered);
        assert!(log.contains("WARN"), "log: {log}");
        assert!(log.contains("late reply discarded, requester already gave up (timed out or cancelled): corr_id=c7 topic=api/v1/data/kbars"), "log: {log}");
    }

    #[cfg(all(feature = "channel", feature = "tokio"))]
    #[test]
    fn test_failed_async_send_removes_entry() {
        // No session: sendRequest cannot return InProgress.
        let client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        let mut msg = SolMsg::new().unwrap();
        msg.set_topic("api/v1/data/kbars");
        msg.set_correlation_id("c8");
        assert!(client.send_request_async_receiver(&msg).is_err());
        assert!(client.inner().async_request_reply_map.is_empty());
    }

    #[cfg(feature = "channel")]
    #[test]
    fn test_failed_sync_send_removes_entry() {
        let client = SolClient::new(SolClientLogLevel::Notice).unwrap();
        let mut msg = SolMsg::new().unwrap();
        msg.set_topic("api/v1/data/kbars");
        msg.set_correlation_id("c9");
        assert!(client.send_request(&msg, 0).is_err());
        assert!(client.inner().request_reply_map.is_empty());
    }
}
