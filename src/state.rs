use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::engine::{evaluate_answer, prepare_exercises, PreparedExercise};
use crate::models::{
    AnswerSubmission, CheckResult, ClientSession, ExercisePack, RestartMode,
};

const SESSION_TTL: Duration = Duration::from_secs(4 * 60 * 60);
const MAX_SESSIONS: usize = 256;

#[derive(Debug)]
struct Session {
    pack: ExercisePack,
    exercises: Vec<PreparedExercise>,
    /// Records first-submission correctness per exercise index.
    outcomes: HashMap<usize, bool>,
    last_touched: Instant,
}

impl Session {
    fn to_client_session(&self, id: &str) -> ClientSession {
        ClientSession {
            session_id: id.to_string(),
            title: self.pack.title.clone(),
            description: self.pack.description.clone(),
            language: self.pack.language.clone(),
            total: self.exercises.len(),
            exercises: self.exercises.iter().map(|e| e.client.clone()).collect(),
        }
    }

    fn score(&self) -> usize {
        self.outcomes.values().filter(|&&ok| ok).count()
    }

    fn missed_indices(&self) -> HashSet<usize> {
        self.outcomes
            .iter()
            .filter_map(|(&idx, &ok)| (!ok).then_some(idx))
            .collect()
    }
}

#[derive(Clone, Default)]
pub struct SessionStore {
    inner: Arc<RwLock<HashMap<String, Session>>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(&self, pack: ExercisePack, shuffle_override: Option<bool>) -> ClientSession {
        let shuffle = shuffle_override.unwrap_or(pack.shuffle_exercises);
        let mut rng = rand::thread_rng();
        let prepared = prepare_exercises(pack.exercises.clone(), shuffle, &mut rng);

        let id = Uuid::new_v4().to_string();
        let session = Session {
            pack,
            exercises: prepared,
            outcomes: HashMap::new(),
            last_touched: Instant::now(),
        };
        let client = session.to_client_session(&id);

        let mut map = self.inner.write().expect("session lock poisoned");
        Self::evict_stale(&mut map);
        map.insert(id, session);
        client
    }

    pub fn check(
        &self,
        session_id: &str,
        exercise_index: usize,
        submission: &AnswerSubmission,
    ) -> Result<CheckResult, StoreError> {
        let mut map = self.inner.write().expect("session lock poisoned");
        let Some(session) = map.get_mut(session_id) else {
            return Err(StoreError::NotFound);
        };
        session.last_touched = Instant::now();

        let Some(prepared) = session.exercises.get(exercise_index) else {
            return Err(StoreError::BadRequest(format!(
                "Índice de ejercicio fuera de rango: {exercise_index}."
            )));
        };

        let outcome = evaluate_answer(prepared, submission).map_err(StoreError::BadRequest)?;
        let explanation = prepared.source.explanation.clone();

        // Keep first-attempt result for fair scoring within a round.
        session
            .outcomes
            .entry(exercise_index)
            .or_insert(outcome.correct);

        let total = session.exercises.len();
        let answered = session.outcomes.len();
        let score = session.score();
        let missed_count = answered.saturating_sub(score);

        Ok(CheckResult {
            correct: outcome.correct,
            score,
            answered,
            total,
            missed_count,
            explanation,
            detail: outcome.detail,
        })
    }

    pub fn restart(
        &self,
        session_id: &str,
        mode: RestartMode,
        shuffle_override: Option<bool>,
    ) -> Result<ClientSession, StoreError> {
        let mut map = self.inner.write().expect("session lock poisoned");
        let Some(session) = map.get_mut(session_id) else {
            return Err(StoreError::NotFound);
        };
        session.last_touched = Instant::now();

        let next_exercises = match mode {
            RestartMode::All => session.pack.exercises.clone(),
            RestartMode::Missed => {
                let missed = session.missed_indices();
                let list: Vec<_> = session
                    .exercises
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| missed.contains(idx))
                    .map(|(_, prep)| prep.source.clone())
                    .collect();
                if list.is_empty() {
                    return Err(StoreError::BadRequest(
                        "No hay ejercicios incorrectos para repasar.".to_string(),
                    ));
                }
                list
            }
        };

        let shuffle = shuffle_override.unwrap_or(session.pack.shuffle_exercises);
        let mut rng = rand::thread_rng();
        session.exercises = prepare_exercises(next_exercises, shuffle, &mut rng);
        session.outcomes.clear();

        Ok(session.to_client_session(session_id))
    }

    fn evict_stale(map: &mut HashMap<String, Session>) {
        let now = Instant::now();
        map.retain(|_, s| now.duration_since(s.last_touched) < SESSION_TTL);

        while map.len() >= MAX_SESSIONS {
            if let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, s)| s.last_touched)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            } else {
                break;
            }
        }
    }
}

#[derive(Debug)]
pub enum StoreError {
    NotFound,
    BadRequest(String),
}
