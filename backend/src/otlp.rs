use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

use chrono::Utc;
use opentelemetry_proto::tonic::collector::logs::v1::ExportLogsServiceRequest;
use opentelemetry_proto::tonic::common::v1::{KeyValue, any_value};
use opentelemetry_proto::tonic::logs::v1::{LogRecord, ResourceLogs};
use prost::Message;
use thiserror::Error;

use crate::domain::normalized_event::SourceSessionId;

pub const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtlpEvidence {
    pub fingerprint: String,
    pub source_session_id: Option<SourceSessionId>,
    pub conversation_id: Option<String>,
    pub turn_id: Option<String>,
    pub item_id: Option<String>,
    pub call_id: Option<String>,
    pub event_name: String,
    pub tool_kind: Option<String>,
    pub status: Option<String>,
    pub duration_ms: Option<u64>,
    pub occurred_at_ms: i64,
    pub observed_at_ms: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OtlpCommitSummary {
    pub accepted_records: u64,
    pub matched_records: u64,
    pub unmatched_records: u64,
    pub ambiguous_records: u64,
    pub max_observed_at_ms: Option<i64>,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OtlpBatchAccounting {
    total_records: u64,
    compatible_records: u64,
    unsupported_records: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecodedOtlpBatch {
    evidence: Vec<OtlpEvidence>,
    accounting: OtlpBatchAccounting,
}

impl DecodedOtlpBatch {
    pub fn into_parts(self) -> (Vec<OtlpEvidence>, OtlpBatchAccounting) {
        (self.evidence, self.accounting)
    }
}

impl Deref for DecodedOtlpBatch {
    type Target = [OtlpEvidence];

    fn deref(&self) -> &Self::Target {
        &self.evidence
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtlpStatusSnapshot {
    pub endpoint: String,
    pub enabled: bool,
    pub configured: bool,
    pub status: OtlpStatus,
    pub received_batches: u64,
    pub received_records: u64,
    pub compatible_records: u64,
    pub unsupported_records: u64,
    pub matched_records: u64,
    pub unmatched_records: u64,
    pub ambiguous_records: u64,
    pub rejected_batches: u64,
    pub last_received_at_ms: Option<i64>,
    pub last_compatible_at_ms: Option<i64>,
    pub last_lag_ms: Option<u64>,
    pub compatibility: OtlpCompatibility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtlpCompatibility {
    Waiting,
    Compatible,
    NoCompatibleEvidence,
}

impl OtlpCompatibility {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Compatible => "compatible",
            Self::NoCompatibleEvidence => "no_compatible_evidence",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtlpStatus {
    Disabled,
    Ready,
    Active,
    Idle,
}

impl OtlpStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Ready => "ready",
            Self::Active => "active",
            Self::Idle => "idle",
        }
    }
}

#[derive(Clone)]
pub struct OtlpState {
    endpoint: Arc<str>,
    config_path: Option<Arc<PathBuf>>,
    enabled: Arc<AtomicBool>,
    configured: Arc<AtomicBool>,
    received_batches: Arc<AtomicU64>,
    received_records: Arc<AtomicU64>,
    compatible_records: Arc<AtomicU64>,
    unsupported_records: Arc<AtomicU64>,
    matched_records: Arc<AtomicU64>,
    unmatched_records: Arc<AtomicU64>,
    ambiguous_records: Arc<AtomicU64>,
    rejected_batches: Arc<AtomicU64>,
    last_received_at_ms: Arc<AtomicI64>,
    last_compatible_at_ms: Arc<AtomicI64>,
    last_lag_ms: Arc<AtomicU64>,
}

impl OtlpState {
    pub fn new(enabled: bool) -> Self {
        Self {
            endpoint: Arc::from(""),
            config_path: None,
            enabled: Arc::new(AtomicBool::new(enabled)),
            configured: Arc::new(AtomicBool::new(false)),
            received_batches: Arc::new(AtomicU64::new(0)),
            received_records: Arc::new(AtomicU64::new(0)),
            compatible_records: Arc::new(AtomicU64::new(0)),
            unsupported_records: Arc::new(AtomicU64::new(0)),
            matched_records: Arc::new(AtomicU64::new(0)),
            unmatched_records: Arc::new(AtomicU64::new(0)),
            ambiguous_records: Arc::new(AtomicU64::new(0)),
            rejected_batches: Arc::new(AtomicU64::new(0)),
            last_received_at_ms: Arc::new(AtomicI64::new(0)),
            last_compatible_at_ms: Arc::new(AtomicI64::new(0)),
            last_lag_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<Arc<str>>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    pub fn with_config_path(mut self, config_path: PathBuf) -> Self {
        self.config_path = Some(Arc::new(config_path));
        self
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub async fn configure_codex(&self) -> Result<(), crate::otlp_config::OtlpConfigError> {
        crate::otlp_config::write_otlp_config(
            self.config_path.as_deref().map(PathBuf::as_path),
            &self.endpoint,
        )
        .await?;
        self.configured.store(true, Ordering::Release);
        Ok(())
    }

    pub async fn enable_if_codex_configured(
        &self,
    ) -> Result<bool, crate::otlp_config::OtlpConfigError> {
        let configured = crate::otlp_config::matches_otlp_config(
            self.config_path.as_deref().map(PathBuf::as_path),
            &self.endpoint,
        )
        .await?;
        self.configured.store(configured, Ordering::Release);
        if configured {
            self.set_enabled(true);
        }
        Ok(configured)
    }

    pub fn record_rejection(&self) {
        self.rejected_batches.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_ingest(
        &self,
        accounting: OtlpBatchAccounting,
        summary: OtlpCommitSummary,
        received_at_ms: i64,
    ) {
        self.received_batches.fetch_add(1, Ordering::Relaxed);
        self.received_records
            .fetch_add(accounting.total_records, Ordering::Relaxed);
        self.compatible_records
            .fetch_add(accounting.compatible_records, Ordering::Relaxed);
        self.unsupported_records
            .fetch_add(accounting.unsupported_records, Ordering::Relaxed);
        self.matched_records
            .fetch_add(summary.matched_records, Ordering::Relaxed);
        self.unmatched_records
            .fetch_add(summary.unmatched_records, Ordering::Relaxed);
        self.ambiguous_records
            .fetch_add(summary.ambiguous_records, Ordering::Relaxed);
        self.last_received_at_ms
            .store(received_at_ms, Ordering::Release);
        if accounting.compatible_records > 0 {
            self.last_compatible_at_ms
                .store(received_at_ms, Ordering::Release);
            if let Some(observed_at_ms) = summary.max_observed_at_ms {
                let lag_ms = received_at_ms.saturating_sub(observed_at_ms).max(0) as u64;
                self.last_lag_ms.store(lag_ms, Ordering::Release);
            }
        }
    }

    pub fn status(&self) -> OtlpStatusSnapshot {
        let enabled = self.enabled();
        let last_received_at_ms = match self.last_received_at_ms.load(Ordering::Acquire) {
            0 => None,
            value => Some(value),
        };
        let last_compatible_at_ms = match self.last_compatible_at_ms.load(Ordering::Acquire) {
            0 => None,
            value => Some(value),
        };
        let received_records = self.received_records.load(Ordering::Relaxed);
        let compatible_records = self.compatible_records.load(Ordering::Relaxed);
        let compatibility = if compatible_records > 0 {
            OtlpCompatibility::Compatible
        } else if received_records > 0 {
            OtlpCompatibility::NoCompatibleEvidence
        } else {
            OtlpCompatibility::Waiting
        };
        let status = if !enabled {
            OtlpStatus::Disabled
        } else if last_received_at_ms.is_none() {
            OtlpStatus::Ready
        } else if Utc::now()
            .timestamp_millis()
            .saturating_sub(last_received_at_ms.unwrap_or_default())
            <= 30_000
        {
            OtlpStatus::Active
        } else {
            OtlpStatus::Idle
        };
        OtlpStatusSnapshot {
            endpoint: self.endpoint.to_string(),
            enabled,
            configured: self.configured.load(Ordering::Acquire),
            status,
            received_batches: self.received_batches.load(Ordering::Relaxed),
            received_records,
            compatible_records,
            unsupported_records: self.unsupported_records.load(Ordering::Relaxed),
            matched_records: self.matched_records.load(Ordering::Relaxed),
            unmatched_records: self.unmatched_records.load(Ordering::Relaxed),
            ambiguous_records: self.ambiguous_records.load(Ordering::Relaxed),
            rejected_batches: self.rejected_batches.load(Ordering::Relaxed),
            last_received_at_ms,
            last_compatible_at_ms,
            last_lag_ms: (self.last_lag_ms.load(Ordering::Acquire) > 0)
                .then(|| self.last_lag_ms.load(Ordering::Acquire)),
            compatibility,
        }
    }
}

impl Default for OtlpState {
    fn default() -> Self {
        Self::new(false)
    }
}

#[derive(Debug, Error)]
pub enum OtlpDecodeError {
    #[error("unsupported content type")]
    UnsupportedContentType,
    #[error("invalid OTLP payload")]
    InvalidPayload,
}

pub fn decode_payload(
    content_type: &str,
    payload: &[u8],
) -> Result<DecodedOtlpBatch, OtlpDecodeError> {
    if payload.len() > MAX_BODY_BYTES {
        return Err(OtlpDecodeError::InvalidPayload);
    }
    let request = if content_type.eq_ignore_ascii_case("application/x-protobuf") {
        ExportLogsServiceRequest::decode(payload).map_err(|_| OtlpDecodeError::InvalidPayload)?
    } else if content_type.eq_ignore_ascii_case("application/json") {
        serde_json::from_slice(payload).map_err(|_| OtlpDecodeError::InvalidPayload)?
    } else {
        return Err(OtlpDecodeError::UnsupportedContentType);
    };
    Ok(extract_evidence(request.resource_logs))
}

fn extract_evidence(resources: Vec<ResourceLogs>) -> DecodedOtlpBatch {
    let mut evidence = Vec::new();
    let mut total_records = 0_u64;
    for resource in resources {
        let resource_attributes = resource
            .resource
            .map(|value| value.attributes)
            .unwrap_or_default();
        for scope in resource.scope_logs {
            for record in scope.log_records {
                total_records += 1;
                if let Some(item) = normalize_record(&resource_attributes, record) {
                    evidence.push(item);
                }
            }
        }
    }
    let compatible_records = evidence.len() as u64;
    DecodedOtlpBatch {
        evidence,
        accounting: OtlpBatchAccounting {
            total_records,
            compatible_records,
            unsupported_records: total_records - compatible_records,
        },
    }
}

fn normalize_record(resource_attributes: &[KeyValue], record: LogRecord) -> Option<OtlpEvidence> {
    let event_name = if is_allowed_event_name(&record.event_name) {
        Some(record.event_name.clone())
    } else {
        string_attribute(
            resource_attributes,
            &record.attributes,
            &["codex.event.name", "event.name"],
        )
        .filter(|value| is_allowed_event_name(value))
    }?;
    let occurred_at_ms = nanos_to_ms(record.time_unix_nano)
        .or_else(|| nanos_to_ms(record.observed_time_unix_nano))?;
    let observed_at_ms = nanos_to_ms(record.observed_time_unix_nano)
        .or_else(|| nanos_to_ms(record.time_unix_nano))
        .unwrap_or(occurred_at_ms);
    let source_session_id = string_attribute(
        resource_attributes,
        &record.attributes,
        &[
            "codex.session.id",
            "codex.conversation.id",
            "codex.thread.id",
            "session.id",
            "conversation.id",
            "thread.id",
        ],
    )
    .and_then(|value| SourceSessionId::parse(&value));
    let conversation_id = string_attribute(
        resource_attributes,
        &record.attributes,
        &["codex.conversation.id", "conversation.id"],
    );
    let turn_id = string_attribute(
        resource_attributes,
        &record.attributes,
        &["codex.turn.id", "turn.id"],
    );
    let item_id = string_attribute(
        resource_attributes,
        &record.attributes,
        &["codex.item.id", "item.id"],
    );
    let call_id = string_attribute(
        resource_attributes,
        &record.attributes,
        &["call_id", "codex.call_id"],
    );
    let tool_kind = string_attribute(
        resource_attributes,
        &record.attributes,
        &["tool_name", "codex.tool_name"],
    );
    let status =
        string_attribute(resource_attributes, &record.attributes, &["status"]).or_else(|| {
            boolean_attribute(resource_attributes, &record.attributes, &["success"]).map(
                |success| {
                    if success {
                        "success".to_owned()
                    } else {
                        "failure".to_owned()
                    }
                },
            )
        });
    let duration_ms = numeric_attribute(resource_attributes, &record.attributes, &["duration_ms"]);
    if source_session_id.is_none() && turn_id.is_none() && item_id.is_none() && call_id.is_none() {
        return None;
    }
    let fingerprint = fingerprint(
        &record,
        &event_name,
        &format!(
            "{}:{}:{}:{}",
            source_session_id
                .map(|value| value.as_string())
                .unwrap_or_default(),
            turn_id.as_deref().unwrap_or_default(),
            item_id.as_deref().unwrap_or_default(),
            call_id.as_deref().unwrap_or_default()
        ),
        occurred_at_ms,
        duration_ms,
    );
    Some(OtlpEvidence {
        fingerprint,
        source_session_id,
        conversation_id,
        turn_id,
        item_id,
        call_id,
        event_name,
        tool_kind,
        status,
        duration_ms,
        occurred_at_ms,
        observed_at_ms,
    })
}

fn string_attribute(
    resource_attributes: &[KeyValue],
    record_attributes: &[KeyValue],
    keys: &[&str],
) -> Option<String> {
    keys.iter().find_map(|key| {
        find_string(record_attributes, key).or_else(|| find_string(resource_attributes, key))
    })
}

fn find_string(attributes: &[KeyValue], key: &str) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.key == key)
        .and_then(|attribute| attribute.value.as_ref())
        .and_then(|value| match value.value.as_ref()? {
            any_value::Value::StringValue(value) => Some(value.clone()),
            _ => None,
        })
        .filter(|value| is_safe_value(value))
}

fn numeric_attribute(
    resource_attributes: &[KeyValue],
    record_attributes: &[KeyValue],
    keys: &[&str],
) -> Option<u64> {
    keys.iter().find_map(|key| {
        find_number(record_attributes, key).or_else(|| find_number(resource_attributes, key))
    })
}

fn find_number(attributes: &[KeyValue], key: &str) -> Option<u64> {
    let value = attributes
        .iter()
        .find(|attribute| attribute.key == key)
        .and_then(|attribute| attribute.value.as_ref())?;
    match value.value.as_ref()? {
        any_value::Value::IntValue(value) if *value >= 0 => (*value).try_into().ok(),
        any_value::Value::DoubleValue(value)
            if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 =>
        {
            (*value as u128).try_into().ok()
        }
        any_value::Value::StringValue(value) if is_safe_value(value) => value.parse().ok(),
        _ => None,
    }
}

fn boolean_attribute(
    resource_attributes: &[KeyValue],
    record_attributes: &[KeyValue],
    keys: &[&str],
) -> Option<bool> {
    keys.iter().find_map(|key| {
        find_bool(record_attributes, key).or_else(|| find_bool(resource_attributes, key))
    })
}

fn find_bool(attributes: &[KeyValue], key: &str) -> Option<bool> {
    attributes
        .iter()
        .find(|attribute| attribute.key == key)
        .and_then(|attribute| attribute.value.as_ref())
        .and_then(|value| match value.value.as_ref()? {
            any_value::Value::BoolValue(value) => Some(*value),
            any_value::Value::StringValue(value) => match value.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            _ => None,
        })
}

fn is_allowed_event_name(value: &str) -> bool {
    matches!(
        value,
        "codex.api_request" | "codex.websocket_request" | "codex.sse_event" | "codex.tool_result"
    )
}

fn is_safe_value(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn nanos_to_ms(value: u64) -> Option<i64> {
    (value > 0)
        .then_some(value / 1_000_000)
        .and_then(|value| i64::try_from(value).ok())
}

fn fingerprint(
    record: &LogRecord,
    event_name: &str,
    identity: &str,
    occurred_at_ms: i64,
    duration_ms: Option<u64>,
) -> String {
    let trace = bytes_hex(&record.trace_id);
    let span = bytes_hex(&record.span_id);
    format!(
        "otlp:{trace}:{span}:{event_name}:{identity}:{occurred_at_ms}:{}",
        duration_ms.unwrap_or_default()
    )
}

fn bytes_hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use opentelemetry_proto::tonic::common::v1::{AnyValue, KeyValue, any_value};
    use opentelemetry_proto::tonic::logs::v1::{LogRecord, ResourceLogs, ScopeLogs};
    use opentelemetry_proto::tonic::resource::v1::Resource;

    use super::*;

    #[test]
    fn decode_keeps_allowlisted_metadata_only() {
        let request = ExportLogsServiceRequest {
            resource_logs: vec![ResourceLogs {
                resource: Some(Resource {
                    attributes: vec![string_attribute_for(
                        "conversation.id",
                        "11111111-2222-4333-8444-555555555555",
                    )],
                    dropped_attributes_count: 0,
                    entity_refs: Vec::new(),
                }),
                scope_logs: vec![ScopeLogs {
                    scope: None,
                    log_records: vec![
                        LogRecord {
                            time_unix_nano: 1_720_958_400_000_000_000,
                            observed_time_unix_nano: 1_720_958_400_010_000_000,
                            body: Some(AnyValue {
                                value: Some(any_value::Value::StringValue(
                                    "PROMPT_CANARY_DO_NOT_PERSIST".to_owned(),
                                )),
                            }),
                            attributes: vec![
                                string_attribute_for("event.name", "codex.api_request"),
                                string_attribute_for("turn.id", "turn-1"),
                                int_attribute_for("duration_ms", 42),
                                bool_attribute_for("success", true),
                            ],
                            ..LogRecord::default()
                        },
                        LogRecord {
                            time_unix_nano: 1_720_958_401_000_000_000,
                            observed_time_unix_nano: 1_720_958_401_010_000_000,
                            event_name: "codex.tool_result".to_owned(),
                            attributes: vec![
                                string_attribute_for("call_id", "call-1"),
                                string_attribute_for("tool_name", "exec_command"),
                                int_attribute_for("duration_ms", 84),
                                bool_attribute_for("success", false),
                            ],
                            ..LogRecord::default()
                        },
                        LogRecord {
                            time_unix_nano: 1_720_958_402_000_000_000,
                            observed_time_unix_nano: 1_720_958_402_010_000_000,
                            event_name: "codex.sse_event".to_owned(),
                            ..LogRecord::default()
                        },
                    ],
                    schema_url: String::new(),
                }],
                schema_url: String::new(),
            }],
        };
        let mut payload = Vec::new();
        request.encode(&mut payload).unwrap();
        let evidence = decode_payload("application/x-protobuf", &payload).unwrap();
        assert_eq!(evidence.len(), 3);
        assert_eq!(evidence[0].duration_ms, Some(42));
        assert_eq!(evidence[0].status.as_deref(), Some("success"));
        assert_eq!(evidence[1].tool_kind.as_deref(), Some("exec_command"));
        assert_eq!(evidence[1].status.as_deref(), Some("failure"));
        assert_eq!(evidence[2].event_name, "codex.sse_event");
        assert_eq!(evidence[2].duration_ms, None);
        assert!(!format!("{:?}", evidence).contains("PROMPT_CANARY_DO_NOT_PERSIST"));
    }

    #[test]
    fn rejects_unsupported_and_oversized_payloads() {
        assert_eq!(
            decode_payload("text/plain", b"{}").unwrap_err().to_string(),
            "unsupported content type"
        );
        assert!(decode_payload("application/json", &vec![b'x'; MAX_BODY_BYTES + 1]).is_err());
    }

    fn string_attribute_for(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_owned(),
            value: Some(AnyValue {
                value: Some(any_value::Value::StringValue(value.to_owned())),
            }),
            key_strindex: 0,
        }
    }

    fn int_attribute_for(key: &str, value: i64) -> KeyValue {
        KeyValue {
            key: key.to_owned(),
            value: Some(AnyValue {
                value: Some(any_value::Value::IntValue(value)),
            }),
            key_strindex: 0,
        }
    }

    fn bool_attribute_for(key: &str, value: bool) -> KeyValue {
        KeyValue {
            key: key.to_owned(),
            value: Some(AnyValue {
                value: Some(any_value::Value::BoolValue(value)),
            }),
            key_strindex: 0,
        }
    }
}
