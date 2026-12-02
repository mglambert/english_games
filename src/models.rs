use serde::{Deserialize, Serialize};

/// Top-level structure loaded from a user-provided JSON, TOML, or YAML file.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExercisePack {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub shuffle_exercises: bool,
    pub exercises: Vec<Exercise>,
}

/// A single exercise entry combining optional common metadata with its game-specific variant.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Exercise {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    #[serde(flatten)]
    pub kind: ExerciseKind,
}

/// Extensible enum of supported language-learning game types.
/// To add a new game, add a variant here and handle it in `parser.rs`, `engine.rs`, and `app.js`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExerciseKind {
    /// Complete one or more missing segments marked with `___` inside a sentence.
    FillBlank {
        sentence: String,
        answers: Vec<AcceptedAnswer>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choices: Option<Vec<String>>,
    },
    /// Arrange shuffled words/chunks into the correct sentence.
    OrderWords {
        words: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        distractors: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
    },
    /// Arrange full sentences into a coherent paragraph.
    OrderSentences {
        sentences: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
    },
    /// Match corresponding pairs across two shuffled columns.
    MatchPairs {
        pairs: Vec<MatchPair>,
    },
}

impl ExerciseKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            ExerciseKind::FillBlank { .. } => "fill_blank",
            ExerciseKind::OrderWords { .. } => "order_words",
            ExerciseKind::OrderSentences { .. } => "order_sentences",
            ExerciseKind::MatchPairs { .. } => "match_pairs",
        }
    }
}

/// Allows specifying either a single accepted answer (`"went"`) or multiple valid
/// variants (`["don't", "do not"]`) for a blank.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum AcceptedAnswer {
    Single(String),
    Multiple(Vec<String>),
}

impl AcceptedAnswer {
    pub fn variants(&self) -> Vec<&str> {
        match self {
            AcceptedAnswer::Single(s) => vec![s.as_str()],
            AcceptedAnswer::Multiple(list) => list.iter().map(String::as_str).collect(),
        }
    }

    pub fn display(&self) -> String {
        match self {
            AcceptedAnswer::Single(s) => s.trim().to_string(),
            AcceptedAnswer::Multiple(list) => list
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" / "),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct MatchPair {
    pub left: String,
    pub right: String,
}

// ---------------------------------------------------------------------------
// API Request & Response DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CreateSessionRequest {
    pub filename: String,
    pub content: String,
    #[serde(default)]
    pub shuffle_exercises: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientSession {
    pub session_id: String,
    pub title: String,
    pub description: Option<String>,
    pub language: Option<String>,
    pub total: usize,
    pub exercises: Vec<ClientExercise>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientExercise {
    pub index: usize,
    #[serde(rename = "type")]
    pub exercise_type: &'static str,
    pub prompt: Option<String>,
    pub hint: Option<String>,
    pub payload: ClientPayload,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientPayload {
    FillBlank {
        segments: Vec<String>,
        blank_count: usize,
        choices: Option<Vec<String>>,
    },
    OrderWords {
        tokens: Vec<String>,
        context: Option<String>,
    },
    OrderSentences {
        items: Vec<SentenceItem>,
        context: Option<String>,
    },
    MatchPairs {
        left: Vec<String>,
        right: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentenceItem {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct CheckRequest {
    pub exercise_index: usize,
    pub answer: AnswerSubmission,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnswerSubmission {
    FillBlank { values: Vec<String> },
    OrderWords { words: Vec<String> },
    OrderSentences { ordered_ids: Vec<String> },
    MatchPairs { pairs: Vec<MatchPair> },
}

#[derive(Debug, Serialize)]
pub struct CheckResult {
    pub correct: bool,
    pub score: usize,
    pub answered: usize,
    pub total: usize,
    pub missed_count: usize,
    pub explanation: Option<String>,
    pub detail: FeedbackDetail,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedbackDetail {
    FillBlank {
        blank_results: Vec<bool>,
        expected: Vec<String>,
    },
    OrderWords {
        expected: Vec<String>,
    },
    OrderSentences {
        position_results: Vec<bool>,
        expected: Vec<String>,
    },
    MatchPairs {
        pair_results: Vec<PairFeedback>,
        expected: Vec<MatchPair>,
    },
}

#[derive(Debug, Serialize)]
pub struct PairFeedback {
    pub left: String,
    pub right: String,
    pub correct: bool,
}

#[derive(Debug, Deserialize)]
pub struct RestartRequest {
    #[serde(default = "default_restart_mode")]
    pub mode: RestartMode,
    #[serde(default)]
    pub shuffle_exercises: Option<bool>,
}

fn default_restart_mode() -> RestartMode {
    RestartMode::All
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RestartMode {
    All,
    Missed,
}

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub error: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl ApiError {
    pub fn single(msg: impl Into<String>) -> Self {
        Self {
            error: msg.into(),
            details: Vec::new(),
        }
    }

    pub fn validation(details: Vec<String>) -> Self {
        Self {
            error: "El archivo contiene errores de validación.".to_string(),
            details,
        }
    }
}
