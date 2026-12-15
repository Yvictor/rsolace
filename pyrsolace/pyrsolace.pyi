from typing import Callable, Optional, List, Any
from enum import Enum

class LogLevel(Enum):
    Debug = 1
    Info = 2
    Warn = 3
    Error = 4

class ReturnCode(Enum):
    Ok = 0
    WouldBlock = 1
    InProgress = 2
    NotReady = 3
    Eos = 4
    NotFound = 5
    NoEvent = 6
    InComplete = 7
    Rollback = 8
    Fail = 9

class DeliveryMode(Enum):
    Direct = 0
    Persistent = 16
    NonPersistent = 32

class DestType(Enum):
    Topic = 0
    Queue = 1
    TopicTemp = 2
    QueueTemp = 3

class SessionEvent(Enum):
    UpNotice = 0
    DownError = 1
    ConnectFailedError = 2
    RejectedMsgError = 3
    SubscriptionError = 4
    RxMsgTooBigError = 5
    Acknowledgement = 6
    AssuredPublishingUp = 7
    AssuredConnectFailed = 8
    TeUnsubscribeError = 9
    TeUnsubscribeOk = 10
    CanSend = 11
    ReconnectingNotice = 12
    ReconnectedNotice = 13
    ProvisionError = 14
    ProvisionOk = 15
    SubscriptionOk = 16
    VirtualRouterNameChanged = 17
    ModifyPropOk = 18
    ModifyPropFail = 19
    RepublishUnackedMessages = 20

class SessionCapability(Enum):
    PubGuaranteed = "SESSION_CAPABILITY_PUB_GUARANTEED"
    SubFlowGuaranteed = "SESSION_CAPABILITY_SUB_FLOW_GUARANTEED"
    Browser = "SESSION_CAPABILITY_BROWSER"
    TempEndpoint = "SESSION_CAPABILITY_TEMP_ENDPOINT"
    Jndi = "SESSION_CAPABILITY_JNDI"
    Compression = "SESSION_CAPABILITY_COMPRESSION"
    Selector = "SESSION_CAPABILITY_SELECTOR"
    EndpointManagement = "SESSION_CAPABILITY_ENDPOINT_MANAGEMENT"
    MaxGuaranteedMsgSize = "SESSION_CAPABILITY_MAX_GUARANTEED_MSG_SIZE"
    MaxDirectMsgSize = "SESSION_CAPABILITY_MAX_DIRECT_MSG_SIZE"
    EndpointMessageTtl = "SESSION_CAPABILITY_ENDPOINT_MESSAGE_TTL"
    QueueSubscriptions = "SESSION_CAPABILITY_QUEUE_SUBSCRIPTIONS"
    SubscriptionManager = "SESSION_CAPABILITY_SUBSCRIPTION_MANAGER"
    MessageEliding = "SESSION_CAPABILITY_MESSAGE_ELIDING"
    NoLocal = "SESSION_CAPABILITY_NO_LOCAL"
    PerTopicSequenceNumbering = "SESSION_CAPABILITY_PER_TOPIC_SEQUENCE_NUMBERING"
    EndpointDiscardBehavior = "SESSION_CAPABILITY_ENDPOINT_DISCARD_BEHAVIOR"
    ActiveFlowIndication = "SESSION_CAPABILITY_ACTIVE_FLOW_INDICATION"
    TransactedSession = "SESSION_CAPABILITY_TRANSACTED_SESSION"
    OpenMama = "SESSION_CAPABILITY_OPENMAMA"
    MessageReplay = "SESSION_CAPABILITY_MESSAGE_REPLAY"
    CompressedSsl = "SESSION_CAPABILITY_COMPRESSED_SSL"
    LongSelectors = "SESSION_CAPABILITY_LONG_SELECTORS"
    SharedSubscriptions = "SESSION_CAPABILITY_SHARED_SUBSCRIPTIONS"
    BrReplayErrorId = "SESSION_CAPABILITY_BR_REPLAY_ERRORID"
    AdAppAckFailed = "SESSION_CAPABILITY_AD_APP_ACK_FAILED"
    VarLenExtParam = "SESSION_CAPABILITY_VAR_LEN_EXT_PARAM"
    AdCtrlVersionMin = "SESSION_CAPABILITY_ADCTRL_VERSION_MIN"
    AdCtrlVersionMax = "SESSION_CAPABILITY_ADCTRL_VERSION_MAX"
    SupportsXpeSubscriptions = "SESSION_CAPABILITY_SUPPORTS_XPE_SUBSCRIPTIONS"
    CutThrough = "SESSION_CAPABILITY_CUT_THROUGH"

class SubscribeFlag(Enum):
    WaitForConfirm = 2
    LocalDispatchOnly = 8
    RequestConfirm = 16

class CacheRequestFlag(Enum):
    NoSubscribe = 1
    LiveDataFulfill = 2
    LiveDataQueue = 4
    LiveDataFlowThru = 8
    NowaitReply = 16

class CacheStatus(Enum):
    Invalid = -1
    Live = 0
    Cache = 1
    Suspect = 2

def init_tracing_logger(
    level: LogLevel,
    display_line_number: bool = False,
    display_thread_names: bool = False,
    display_thread_ids: bool = False,
    display_filename: bool = False,
) -> None: ...

class Event:
    info: str
    response_code: int
    @property
    def correlation_tag(self) -> Optional[int]: ...
    session_event: SessionEvent
    def get_session_event_string(self) -> str: ...

class Dest:
    def __init__(self, dest_type: DestType, dest: str): ...
    def get_dest_type(self) -> DestType: ...
    def set_dest_type(self, dest_type: DestType) -> None: ...
    def get_dest_name(self) -> str: ...
    def set_dest_name(self, dest_name: str) -> None: ...

class Msg:
    delivery_mode: DeliveryMode
    dest: Optional[Dest]
    topic: Optional[str]
    data: bytes
    reply_to: Optional[Dest]
    reply_topic: Optional[str]
    corr_id: Optional[str]
    is_reply: bool
    eligible: bool
    is_p2p: bool
    cos: int
    is_delivery_to_one: bool
    is_discard_indication: bool
    is_cache: bool
    cache_status: CacheStatus
    cache_request_id: Optional[int]
    sender_id: Optional[str]
    sender_timestamp: Optional[int]
    recv_timestamp: Optional[int]
    seq: Optional[int]
    msg_type: Optional[str]

    def __init__(
        self,
        topic: Optional[str],
        data: Optional[bytes],
        corr_id: Optional[str] = None,
        reply_topic: Optional[str] = None,
        is_reply: Optional[bool] = None,
        eligible: Optional[bool] = None,
        cos: int = 1,
        is_delivery_to_one: Optional[bool] = True,
    ): ...
    def set_user_prop(self, key: str, value: str, map_size: int) -> None: ...
    def get_user_prop(self, key: str) -> str: ...
    def dump(self) -> str: ...

class MsgReceiver:
    def recv(self) -> Msg: ...
    def len(self) -> int: ...

class AsyncMsgReceiver:
    async def recv(self) -> Msg: ...
    def len(self) -> int: ...

class EventReceiver:
    def recv(self) -> Event: ...
    def len(self) -> int: ...

class AsyncEventReceiver:
    async def recv(self) -> Event: ...
    def len(self) -> int: ...

class Client:
    def __init__(self): ...
    def set_msg_callback(self, callback: Callable[[Msg], None]) -> None: ...
    def set_event_callback(self, callback: Callable[[Event], None]) -> None: ...
    def set_request_callback(self, callback: Callable[[Msg], None]) -> None: ...
    def set_p2p_callback(self, callback: Callable[[Msg], None]) -> None: ...
    def connect(
        self,
        host: str,
        vpn: str,
        username: str,
        password: str,
        client_name: str = "",
        connect_timeout_ms: int = 3000,
        reconnect_retries: int = 10,
        keep_alive_ms: int = 3000,
        reconnect_retry_wait: int = 3000,
        keep_alive_limit: int = 3,
        compression_level: int = 1,
        connect_retries: int = 3,
        reapply_subscriptions: bool = True,
        generate_sender_id: bool = False,
        generate_sequence_number: bool = False,
        generate_send_timestamps: bool = False,
        generate_rcv_timestamps: bool = False,
        # SSL parameters
        ssl_trust_store_dir: Optional[str] = None,
        ssl_validate_certificate: Optional[bool] = None,
        ssl_validate_certificate_date: Optional[bool] = None,
        ssl_validate_certificate_host: Optional[bool] = None,
        ssl_cipher_suites: Optional[str] = None,
        ssl_excluded_protocols: Optional[str] = None,
        ssl_client_certificate_file: Optional[str] = None,
        ssl_client_private_key_file: Optional[str] = None,
        ssl_client_private_key_file_password: Optional[str] = None,
        ssl_trusted_common_name_list: Optional[str] = None,
        # OAuth2/Authentication parameters
        authentication_scheme: Optional[str] = None,
        oauth2_access_token: Optional[str] = None,
        oauth2_issuer_identifier: Optional[str] = None,
        oidc_id_token: Optional[str] = None,
    ) -> bool: ...
    def disconnect(self) -> None: ...
    def subscribe(self, topic: str) -> ReturnCode: ...
    def unsubscribe(self, topic: str) -> ReturnCode: ...
    def subscribe_ext(self, topic: str, flag: SubscribeFlag) -> ReturnCode: ...
    def unsubscribe_ext(self, topic: str, flag: SubscribeFlag) -> ReturnCode: ...
    def is_capable(self, capability: SessionCapability) -> bool:
        """Check whether a capability is set. Numeric limits such as MaxGuaranteedMsgSize are not returned."""
    def endpoint_subscribe(
        self,
        client_name: str,
        flag: SubscribeFlag,
        topic: str,
        correlation_tag: Optional[int] = None,
    ) -> ReturnCode: ...
    def endpoint_unsubscribe(
        self,
        client_name: str,
        flag: SubscribeFlag,
        topic: str,
        correlation_tag: Optional[int] = None,
    ) -> ReturnCode: ...
    def subscribe_for_client(
        self,
        topic: str,
        client_name: str,
        flag: SubscribeFlag,
        correlation_tag: Optional[int] = None,
    ) -> ReturnCode: ...
    def unsubscribe_for_client(
        self,
        topic: str,
        client_name: str,
        flag: SubscribeFlag,
        correlation_tag: Optional[int] = None,
    ) -> ReturnCode: ...
    def send_msg(self, msg: Msg) -> ReturnCode: ...
    def send_multiple_msg(self, msgs: List[Msg]) -> ReturnCode: ...
    def send_cache_request(
        self,
        topic: str,
        request_id: int,
        cache_name: str,
        max_msgs: int = 0,
        max_age: int = 0,
        request_reply_timeout: int = 10000,
        flag: CacheRequestFlag = CacheRequestFlag.LiveDataFlowThru,
    ) -> ReturnCode: ...
    def send_request(self, msg: Msg, timeout: int = 5000) -> MsgReceiver: ...
    def send_reply(self, rx_msg: Msg, reply_msg: Msg) -> ReturnCode: ...
    def modify_client_info(
        self, app_description: Optional[str], client_name: Optional[str]
    ) -> ReturnCode: ...
    def get_event_receiver(self) -> EventReceiver: ...
    def get_msg_receiver(self) -> MsgReceiver: ...
    def get_p2p_receiver(self) -> MsgReceiver: ...
    def get_request_receiver(self) -> MsgReceiver: ...

    # Async methods - require tokio feature
    async def send_request_async(self, msg: Msg) -> Msg: ...
    def get_async_msg_receiver(self) -> AsyncMsgReceiver: ...
    def get_async_request_receiver(self) -> AsyncMsgReceiver: ...
    def get_async_p2p_receiver(self) -> AsyncMsgReceiver: ...
    def get_async_event_receiver(self) -> AsyncEventReceiver: ...

# SDT (Structured Data Types) functions
def dumps(obj: Any) -> bytes:
    """
    Convert Python object to SDT container bytes.

    Supports the following type mappings:
    - dict -> SDT Map
    - list/tuple -> SDT Stream
    - str -> String field
    - int -> Int32/Int64 field (auto-detected by range)
    - float -> Double field
    - bool -> Boolean field
    - bytes -> ByteArray field
    - None -> Null field
    - Nested structures are supported

    Args:
        obj: Python object to convert

    Returns:
        bytes: SDT container serialized as bytes

    Raises:
        Exception: If object type is not supported

    Example:
        >>> data = {"user_id": 123, "items": [1, 2, 3]}
        >>> sdt_bytes = dumps(data)
        >>> len(sdt_bytes) > 0
        True
    """
    ...

def loads(data: bytes) -> Any:
    """
    Convert SDT container bytes back to Python object.

    This function reconstructs Python objects from SDT container bytes,
    with the following type mappings:
    - SDT Map -> dict
    - SDT Stream -> list
    - String field -> str
    - Int32/Int64 field -> int
    - Double field -> float
    - Boolean field -> bool
    - ByteArray field -> bytes
    - Null field -> None

    Args:
        data: SDT container bytes to convert

    Returns:
        Any: Reconstructed Python object

    Raises:
        Exception: If SDT format is invalid or not yet implemented

    Example:
        >>> original = {"key": "value", "num": 42}
        >>> sdt_bytes = dumps(original)
        >>> reconstructed = loads(sdt_bytes)
        >>> reconstructed == original
        True
    """
    ...
