use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

fn required_option<'de, D, T>(deserializer: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

pub(crate) fn valid_message_ack(response: &serde_json::Value) -> bool {
    response
        .get("id")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|id| id > 0)
        && response
            .get("audience_size")
            .is_none_or(|value| value.as_u64().is_some_and(|count| count > 0))
        && response
            .get("listener_presence")
            .is_none_or(|value| value.as_str() == Some("unknown"))
}

pub(crate) fn validate_capability_report(
    identity: &str,
    name: &str,
    capabilities: &[String],
) -> Result<()> {
    if identity.trim().is_empty()
        || identity.len() > 256
        || name.trim().is_empty()
        || name.len() > 256
        || capabilities.len() > 64
        || capabilities
            .iter()
            .any(|value| value.trim().is_empty() || value.len() > 128)
        || capabilities
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != capabilities.len()
    {
        return Err(AppError::InvalidRequest);
    }
    Ok(())
}

pub const MAX_MESSAGE_BYTES: u64 = 1_048_576;
pub const MAX_RESPONSE_BYTES: u64 = 3 * MAX_MESSAGE_BYTES;
fn is_zero(value: &u8) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DecisionRequest {
    pub identity: String,
    pub agent: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub importance: u8,
    #[serde(default)]
    pub recommendation: Option<usize>,
    #[serde(default)]
    pub reason: Option<String>,
}

impl DecisionRequest {
    pub fn validate(&self) -> Result<()> {
        if self.identity.is_empty()
            || self.agent.is_empty()
            || self.question.is_empty()
            || self.options.iter().any(String::is_empty)
            || self.importance > 5
            || self.activity.as_deref() == Some("")
            || self.action_detail.as_deref() == Some("")
            || self
                .recommendation
                .is_some_and(|index| index >= self.options.len())
            || self.recommendation.is_some() && self.reason.as_deref().is_none_or(str::is_empty)
            || self.reason.as_deref() == Some("")
        {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }
}

/// Editable content proposed for an existing decision; it never replaces it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DecisionProposal {
    pub question: String,
    pub explanation: Option<String>,
    pub context: Option<String>,
    pub action_detail: Option<String>,
    pub options: Vec<String>,
    pub recommendation: Option<usize>,
    pub reason: Option<String>,
}

impl DecisionProposal {
    pub fn validate(&self) -> Result<()> {
        DecisionRequest {
            identity: "proposal".into(),
            agent: "proposal".into(),
            question: self.question.clone(),
            explanation: self.explanation.clone(),
            context: self.context.clone(),
            action_detail: self.action_detail.clone(),
            activity: None,
            options: self.options.clone(),
            importance: 0,
            recommendation: self.recommendation,
            reason: self.reason.clone(),
        }
        .validate()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectFields {
    pub description: String,
    pub status: String,
    pub priority: u8,
}

impl ProjectFields {
    pub fn validate(&self) -> Result<()> {
        if self.priority > 5
            || !matches!(
                self.status.as_str(),
                "in_progress" | "blocked" | "completed"
            )
        {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    SubscribeChanges,
    SubscribeInboxChanges {
        participant: String,
    },
    ListenerPresence {
        participant: String,
    },
    ServiceInfo,
    PublishCapabilities {
        identity: String,
        kind: CapabilityKind,
        name: String,
        capabilities: Vec<String>,
    },
    DiscoverCapabilities {
        capability: String,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    SetSourceFeedback {
        identity: String,
        source: String,
        unhelpful: bool,
        note: String,
    },
    SourceAttentionPage {
        #[serde(default)]
        offset: usize,
    },
    SourceRecordsPage {
        source: String,
        #[serde(default)]
        after: Option<SearchCursor>,
    },
    ReportDeliveryRejection {
        report: DeliveryRejectionReport,
    },
    ActivityTimelinePage {
        kind: HistoryKind,
        id: i64,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_transitions: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_corrections: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_recipient_states: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_deferrals: bool,
    },
    UnansweredMessagesPage {
        #[serde(default)]
        offset: usize,
    },
    DelegateWork {
        delegation: DelegationRequest,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    RespondDelegation {
        response: DelegationResponse,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    OperatorSeenState {
        kind: HistoryKind,
        id: i64,
    },
    OperatorReviewPage {
        #[serde(default)]
        after: Option<SearchCursor>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        attention_only: bool,
    },
    OperatorRecordSnapshot {
        kind: HistoryKind,
        id: i64,
    },
    MarkOperatorSeen {
        kind: HistoryKind,
        id: i64,
        revision: i64,
    },
    Overview,
    DecisionCount,
    GrantStandingApproval {
        identity: String,
        participant: String,
        action_class: String,
        report_back: String,
    },
    RevokeStandingApproval {
        identity: String,
        id: i64,
    },
    CheckStandingApproval {
        participant: String,
        action_class: String,
    },
    StandingApprovalsPage {
        #[serde(default)]
        offset: usize,
    },
    PrimaryObjective,
    SetPrimaryObjective {
        project_id: Option<String>,
        expected_revision: i64,
    },
    ResurfacingPolicy,
    SetResurfacingPolicy {
        interval_seconds: Option<i64>,
        max_importance: u8,
    },
    ResurfacingPage {
        #[serde(default)]
        offset: usize,
    },
    GroupedResurfacingPage {
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
    },
    AcknowledgeResurfacing {
        id: i64,
        identity: String,
    },
    Submit {
        request: DecisionRequest,
    },
    SubmitProjectDecision {
        project_id: String,
        request: DecisionRequest,
    },
    CreateProject {
        id: String,
        description: String,
        status: String,
        priority: u8,
    },
    UpdateProject {
        id: String,
        description: String,
        status: String,
        priority: u8,
    },
    UpdateProjectIf {
        id: String,
        expected: ProjectFields,
        replacement: ProjectFields,
    },
    ListProjects,
    ActiveProjectsPage {
        #[serde(default)]
        offset: usize,
    },
    CompletedProjectsPage {
        #[serde(default)]
        offset: usize,
    },
    SearchProjects {
        query: String,
        #[serde(default)]
        completed: bool,
        #[serde(default)]
        offset: usize,
    },
    BlockedProjectsPage {
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        offset: usize,
    },
    AttentionProjectsPage {
        as_of: i64,
        stale_after: i64,
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        offset: usize,
    },
    ReportProjectWork {
        identity: String,
        project_id: String,
        owners: Vec<String>,
        update: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
    },
    ReportAgentStatus {
        identity: String,
        agent: String,
        status: String,
    },
    ReportIndependentWork {
        identity: String,
        work_key: String,
        description: String,
        #[serde(default)]
        owners: Option<Vec<String>>,
        #[serde(default)]
        status: Option<String>,
        update: String,
        #[serde(default)]
        decision_id: Option<i64>,
    },
    CompletedWorkPage {
        independent: bool,
        #[serde(default)]
        offset: usize,
    },
    AttentionWorkStatePage {
        independent: bool,
        #[serde(default)]
        offset: usize,
    },
    AttentionWorkPage {
        independent: bool,
        as_of: i64,
        stale_after: i64,
        #[serde(default)]
        offset: usize,
    },
    IndependentWorkPage {
        #[serde(default)]
        offset: usize,
    },
    AgentStatusPage {
        #[serde(default)]
        offset: usize,
    },
    AssociateDecision {
        id: i64,
        project_id: Option<String>,
    },
    AssociateDecisionIf {
        id: i64,
        #[serde(deserialize_with = "required_option")]
        expected_project_id: Option<String>,
        #[serde(deserialize_with = "required_option")]
        project_id: Option<String>,
    },
    List,
    ListDeferred,
    ListPage {
        #[serde(default)]
        deferred: bool,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_newest: bool,
    },
    DecisionQueue {
        #[serde(default)]
        offset: usize,
    },
    GroupedDecisionQueue {
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
    },
    FilteredGroupedDecisionQueue {
        max_importance: u8,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
    },
    DecisionGroupPage {
        id: i64,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
    },
    DeferDecision {
        id: i64,
        identity: String,
    },
    SwapDecisions {
        first: i64,
        first_version: i64,
        second: i64,
        second_version: i64,
        identity: String,
    },
    DecisionStatus {
        id: i64,
        #[serde(default)]
        after: i64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_supersession: bool,
    },
    DecisionEvents {
        agent: String,
        #[serde(default)]
        after: i64,
    },
    DeliveryFailuresPage {
        #[serde(default)]
        offset: usize,
    },
    NoticesPage {
        #[serde(default)]
        include_dismissed: bool,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_order: bool,
    },
    SwapNotices {
        first: i64,
        first_version: i64,
        second: i64,
        second_version: i64,
        identity: String,
    },
    SetImportance {
        id: i64,
        importance: u8,
    },
    ClearImportance {
        id: i64,
    },
    SetDeferred {
        id: i64,
        deferred: bool,
    },
    Get {
        id: i64,
    },
    Answer {
        id: i64,
        index: usize,
    },
    AnswerCustom {
        id: i64,
        value: String,
    },
    SubmitCorrection {
        identity: String,
        decision_id: i64,
        text: String,
    },
    GetCorrection {
        id: i64,
    },
    CorrectionsPage {
        recipient: String,
        #[serde(default)]
        after: i64,
    },
    DecisionCorrectionsPage {
        decision_id: i64,
        #[serde(default)]
        offset: usize,
    },
    AcknowledgeCorrection {
        identity: String,
        id: i64,
        participant: String,
    },
    CreateChannel {
        channel: Channel,
    },
    JoinAll {
        participant: String,
    },
    SendMessage {
        message: Message,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    SendFollowup {
        identity: String,
        kind: HistoryKind,
        source_id: i64,
        recipient: String,
        body: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    ProposeDecisionRevision {
        identity: String,
        decision_id: i64,
        recipient: String,
        proposal: DecisionProposal,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    RequestClarification {
        identity: String,
        decision_id: i64,
        recipient: String,
        body: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    SupersedeDecision {
        identity: String,
        decision_id: i64,
        recipient: String,
        body: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    ReplyProjectReport {
        identity: String,
        report_id: i64,
        recipient: String,
        body: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    ProjectReportRepliesPage {
        report_id: i64,
        #[serde(default)]
        offset: usize,
    },
    GetFollowup {
        id: i64,
    },
    SendPeerFollowup {
        identity: String,
        parent_id: i64,
        sender: String,
        body: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    PeerExchangePage {
        id: i64,
        #[serde(default)]
        offset: usize,
    },
    SubmitWork {
        work: SharedWork,
    },
    ReportSharedWork {
        identity: String,
        id: i64,
        owners: Vec<String>,
        status: String,
        update: String,
        #[serde(default)]
        decision_id: Option<i64>,
    },
    SharedWorkReportsPage {
        #[serde(default)]
        offset: usize,
    },
    SetWorkPolicy {
        policy: String,
    },
    GetWorkPolicy,
    WorkPage {
        #[serde(default)]
        offset: usize,
    },
    GetWork {
        id: i64,
    },
    GetWorkSummary {
        id: i64,
    },
    WorkClaimsPage {
        id: i64,
        #[serde(default)]
        after: i64,
    },
    ClaimWork {
        id: i64,
        participant: String,
        identity: String,
    },
    ReleaseWork {
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
    },
    RecoverWork {
        id: i64,
        identity: String,
    },
    RecoverClaim {
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
    },
    ResolveWork {
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
        result: String,
    },
    Inbox {
        participant: String,
    },
    SetMessageState {
        id: i64,
        participant: String,
        state: String,
    },
    HandleMessage {
        identity: String,
        id: i64,
        participant: String,
        #[serde(default)]
        reply: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    MessageState {
        id: i64,
        participant: String,
    },
    /// Inspect the retained audience and recorded handling state for a message.
    MessageReceiptsPage {
        id: i64,
        #[serde(default)]
        offset: usize,
    },
    PendingInboxPage {
        participant: String,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
    },
    /// Return the first retained message for a participant after an exclusive ID.
    InboxNext {
        participant: String,
        after: i64,
    },
    InboxPage {
        participant: String,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_seen: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_state: bool,
    },
    AgentWorkflowStore,
    AgentWorkflow {
        store: String,
        participant: String,
        action: AgentWorkflowAction,
    },
    SearchMessages {
        query: String,
        #[serde(default)]
        after: i64,
    },
    SearchRecords {
        query: String,
        #[serde(default)]
        after: Option<SearchCursor>,
    },
    ReplyMessage {
        reply: MessageReply,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        observe_listener: bool,
    },
    GetMessageResponse {
        id: i64,
    },
    SubmitNotice {
        notice: CompletionNotice,
    },
    ListNotices {
        #[serde(default)]
        include_dismissed: bool,
    },
    DismissNotice {
        id: i64,
    },
    History {
        kind: HistoryKind,
        id: i64,
    },
    HistoryPage {
        kind: HistoryKind,
        id: i64,
        section: HistorySection,
        #[serde(default)]
        offset: usize,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        root_first: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SharedWork {
    pub identity: String,
    pub body: String,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub activity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingRequest {
    pub id: i64,
    #[serde(default)]
    pub received_at: Option<i64>,
    pub request: DecisionRequest,
    pub importance: u8,
    pub deferred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_seen: Option<OperatorSeen>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OperatorSeen {
    pub revision: i64,
    pub seen_revision: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SuggestedAnswer {
    #[serde(rename = "type")]
    pub answer_type: AnswerType,
    pub index: usize,
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerType {
    Suggested,
    Custom,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CustomAnswer {
    #[serde(rename = "type")]
    pub answer_type: AnswerType,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Channel {
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    Participant,
    Group,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DelegationStatus {
    Completed,
    Blocked,
    Declined,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegationRequest {
    pub identity: String,
    pub channel: String,
    pub sender: String,
    pub recipient: String,
    pub work_key: String,
    pub capability: String,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelegationResponse {
    pub identity: String,
    pub request_id: i64,
    pub sender: String,
    pub work_key: String,
    pub status: DelegationStatus,
    pub result: String,
}

fn valid_delegation_field(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max
}

impl DelegationRequest {
    pub fn validate(&self) -> Result<()> {
        if !valid_delegation_field(&self.identity, 256)
            || !valid_delegation_field(&self.channel, 256)
            || !valid_delegation_field(&self.sender, 256)
            || !valid_delegation_field(&self.recipient, 256)
            || self.sender == self.recipient
            || !valid_delegation_field(&self.work_key, 128)
            || !valid_delegation_field(&self.capability, 128)
            || !valid_delegation_field(&self.task, 64 * 1024)
        {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }
}

impl DelegationResponse {
    pub fn validate(&self) -> Result<()> {
        if !valid_delegation_field(&self.identity, 256)
            || !valid_delegation_field(&self.sender, 256)
            || self.request_id <= 0
            || !valid_delegation_field(&self.work_key, 128)
            || !valid_delegation_field(&self.result, 64 * 1024)
        {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Participant { name: String },
    Group,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub identity: String,
    pub channel: String,
    pub sender: String,
    pub target: Target,
    pub body: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expects_reply: bool,
    #[serde(default)]
    pub context: Option<String>,
    #[serde(default)]
    pub activity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MessageReply {
    pub identity: String,
    pub request_id: i64,
    pub sender: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryRejectionReport {
    pub identity: String,
    pub sender: String,
    pub recipient: String,
    pub submission_identity: String,
    pub context: String,
    pub reason: String,
}

impl DeliveryRejectionReport {
    pub fn validate(&self) -> Result<()> {
        let valid = |value: &str, max: usize| !value.trim().is_empty() && value.len() <= max;
        if !valid(&self.identity, 256)
            || !valid(&self.sender, 256)
            || !valid(&self.recipient, 256)
            || !valid(&self.submission_identity, 256)
            || self.identity == self.submission_identity
            || !valid(&self.context, 4096)
            || !valid(&self.reason, 4096)
        {
            return Err(AppError::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CompletionNotice {
    pub identity: String,
    pub agent: String,
    pub work: String,
    pub result: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecipientState {
    Unread,
    Read,
    Handled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InboxItem {
    pub id: i64,
    pub message: Message,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_seen: Option<OperatorSeen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient_state: Option<RecipientState>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InboxPage {
    pub messages: Vec<InboxItem>,
    pub next_offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoticeItem {
    pub id: i64,
    #[serde(default)]
    pub received_at: Option<i64>,
    pub notice: CompletionNotice,
    pub dismissed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator_seen: Option<OperatorSeen>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentWorkflowAction {
    Init {
        after: i64,
    },
    Status,
    Pending,
    Reserve,
    ReserveV2,
    PendingV2,
    DisableCorrections,
    AckCorrection {
        batch: i64,
        id: i64,
    },
    Track {
        target: AgentTrackKind,
        id: i64,
    },
    Tracks {
        offset: usize,
    },
    Drain {
        #[serde(default)]
        after: Option<i64>,
    },
    Cancel {
        target: AgentEffectTarget,
        id: i64,
        reason: String,
    },
    EffectStatus {
        target: AgentEffectTarget,
        id: i64,
    },
    StartEffect {
        batch: i64,
        target: AgentEffectTarget,
        id: i64,
        effect: String,
        #[serde(default)]
        reviewed_through: Option<i64>,
    },
    FinishEffect {
        target: AgentEffectTarget,
        id: i64,
        effect: String,
        disposition: AgentEffectDisposition,
        detail: String,
    },
    Ack {
        batch: i64,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AgentTrackKind {
    Decision,
    Reply,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AgentEffectTarget {
    Decision,
    Reply,
    Message,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AgentEffectDisposition {
    Completed,
    Held,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    Decision,
    Message,
    Notice,
}

impl HistoryKind {
    pub fn rank(self) -> u8 {
        match self {
            Self::Decision => 0,
            Self::Message => 1,
            Self::Notice => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SearchCursor {
    pub kind: HistoryKind,
    pub id: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RequestPage {
    pub requests: Vec<PendingRequest>,
    pub next_offset: Option<usize>,
    #[serde(default)]
    pub newest_id: Option<i64>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct NoticePage {
    pub notices: Vec<NoticeItem>,
    pub next_offset: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistorySection {
    Decisions,
    Messages,
    Outcomes,
}
