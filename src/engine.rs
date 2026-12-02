use std::collections::{HashMap, HashSet};

use rand::seq::SliceRandom;
use rand::Rng;

use crate::models::{
    AnswerSubmission, ClientExercise, ClientPayload, Exercise, ExerciseKind, FeedbackDetail,
    PairFeedback, SentenceItem,
};
use crate::parser::BLANK_MARKER;

/// Internal server-side representation of a prepared exercise in a session.
#[derive(Debug, Clone)]
pub struct PreparedExercise {
    pub source: Exercise,
    pub client: ClientExercise,
    /// Maps opaque client sentence ID (e.g. "s0") -> true 0-based index in `sentences`.
    pub sentence_id_to_true_index: HashMap<String, usize>,
}

/// Evaluates a single answer without mutating session state.
#[derive(Debug)]
pub struct EvaluationOutcome {
    pub correct: bool,
    pub detail: FeedbackDetail,
}

pub fn normalize_text(input: &str) -> String {
    input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Shuffles a slice and retries a few times if the result happens to equal the original order
/// (when there are at least 2 distinct items).
fn shuffle_non_trivial<T: Clone + PartialEq>(items: &mut [T], rng: &mut impl Rng) {
    if items.len() < 2 {
        return;
    }
    let has_distinct = items.iter().any(|x| x != &items[0]);
    if !has_distinct {
        return;
    }

    let original = items.to_vec();
    for _ in 0..8 {
        items.shuffle(rng);
        if items != original.as_slice() {
            break;
        }
    }
}

pub fn prepare_exercises(
    mut exercises: Vec<Exercise>,
    shuffle_order: bool,
    rng: &mut impl Rng,
) -> Vec<PreparedExercise> {
    if shuffle_order && exercises.len() > 1 {
        exercises.shuffle(rng);
    }

    exercises
        .into_iter()
        .enumerate()
        .map(|(index, exercise)| prepare_one(index, exercise, rng))
        .collect()
}

fn prepare_one(index: usize, exercise: Exercise, rng: &mut impl Rng) -> PreparedExercise {
    let mut sentence_id_to_true_index = HashMap::new();

    let payload = match &exercise.kind {
        ExerciseKind::FillBlank {
            sentence,
            answers,
            choices,
        } => {
            let segments = sentence.split(BLANK_MARKER).map(str::to_string).collect();
            let shuffled_choices = choices.clone().map(|mut opts| {
                opts.shuffle(rng);
                opts
            });
            ClientPayload::FillBlank {
                segments,
                blank_count: answers.len(),
                choices: shuffled_choices,
            }
        }
        ExerciseKind::OrderWords {
            words,
            distractors,
            context,
        } => {
            let mut tokens = Vec::with_capacity(words.len() + distractors.len());
            tokens.extend(words.iter().cloned());
            tokens.extend(distractors.iter().cloned());
            shuffle_non_trivial(&mut tokens, rng);
            ClientPayload::OrderWords {
                tokens,
                context: context.clone(),
            }
        }
        ExerciseKind::OrderSentences { sentences, context } => {
            let mut indexed: Vec<(usize, String)> =
                sentences.iter().cloned().enumerate().collect();
            shuffle_non_trivial(&mut indexed, rng);

            let mut items = Vec::with_capacity(indexed.len());
            for (display_pos, (true_idx, text)) in indexed.into_iter().enumerate() {
                let id = format!("s{display_pos}");
                sentence_id_to_true_index.insert(id.clone(), true_idx);
                items.push(SentenceItem { id, text });
            }

            ClientPayload::OrderSentences {
                items,
                context: context.clone(),
            }
        }
        ExerciseKind::MatchPairs { pairs } => {
            let mut left: Vec<String> = pairs.iter().map(|p| p.left.clone()).collect();
            let mut right: Vec<String> = pairs.iter().map(|p| p.right.clone()).collect();
            left.shuffle(rng);
            right.shuffle(rng);
            ClientPayload::MatchPairs { left, right }
        }
    };

    let client = ClientExercise {
        index,
        exercise_type: exercise.kind.type_name(),
        prompt: exercise.prompt.clone(),
        hint: exercise.hint.clone(),
        payload,
    };

    PreparedExercise {
        source: exercise,
        client,
        sentence_id_to_true_index,
    }
}

pub fn evaluate_answer(
    prepared: &PreparedExercise,
    submission: &AnswerSubmission,
) -> Result<EvaluationOutcome, String> {
    match (&prepared.source.kind, submission) {
        (
            ExerciseKind::FillBlank { answers, .. },
            AnswerSubmission::FillBlank { values },
        ) => {
            if values.len() != answers.len() {
                return Err(format!(
                    "Se esperaban {} respuestas, pero se recibieron {}.",
                    answers.len(),
                    values.len()
                ));
            }

            let mut blank_results = Vec::with_capacity(answers.len());
            let mut expected = Vec::with_capacity(answers.len());

            for (submitted, accepted) in values.iter().zip(answers.iter()) {
                let norm_sub = normalize_text(submitted);
                let is_match = accepted
                    .variants()
                    .into_iter()
                    .any(|variant| normalize_text(variant) == norm_sub);
                blank_results.push(is_match);
                expected.push(accepted.display());
            }

            let correct = blank_results.iter().all(|&ok| ok);
            Ok(EvaluationOutcome {
                correct,
                detail: FeedbackDetail::FillBlank {
                    blank_results,
                    expected,
                },
            })
        }

        (
            ExerciseKind::OrderWords { words, .. },
            AnswerSubmission::OrderWords {
                words: submitted_words,
            },
        ) => {
            let norm_submitted: Vec<String> = submitted_words
                .iter()
                .map(|w| normalize_text(w))
                .filter(|w| !w.is_empty())
                .collect();
            let norm_expected: Vec<String> =
                words.iter().map(|w| normalize_text(w)).collect();

            let correct = norm_submitted == norm_expected;
            Ok(EvaluationOutcome {
                correct,
                detail: FeedbackDetail::OrderWords {
                    expected: words.clone(),
                },
            })
        }

        (
            ExerciseKind::OrderSentences { sentences, .. },
            AnswerSubmission::OrderSentences { ordered_ids },
        ) => {
            if ordered_ids.len() != sentences.len() {
                return Err(format!(
                    "Se esperaban {} oraciones ordenadas, pero se recibieron {}.",
                    sentences.len(),
                    ordered_ids.len()
                ));
            }

            let mut seen_ids = HashSet::new();
            let mut position_results = Vec::with_capacity(sentences.len());

            for (pos, id) in ordered_ids.iter().enumerate() {
                if !seen_ids.insert(id.as_str()) {
                    return Err(format!("ID de oración duplicado en la respuesta: '{id}'."));
                }
                let Some(&true_index) = prepared.sentence_id_to_true_index.get(id) else {
                    return Err(format!("ID de oración inválido: '{id}'."));
                };
                position_results.push(true_index == pos);
            }

            let correct = position_results.iter().all(|&ok| ok);
            Ok(EvaluationOutcome {
                correct,
                detail: FeedbackDetail::OrderSentences {
                    position_results,
                    expected: sentences.clone(),
                },
            })
        }

        (
            ExerciseKind::MatchPairs { pairs },
            AnswerSubmission::MatchPairs {
                pairs: submitted_pairs,
            },
        ) => {
            let expected_map: HashMap<String, String> = pairs
                .iter()
                .map(|p| (normalize_text(&p.left), normalize_text(&p.right)))
                .collect();

            let mut seen_lefts = HashSet::new();
            let mut pair_results = Vec::with_capacity(submitted_pairs.len());

            for pair in submitted_pairs {
                let norm_left = normalize_text(&pair.left);
                let norm_right = normalize_text(&pair.right);
                let is_unique = seen_lefts.insert(norm_left.clone());
                let is_match = is_unique
                    && expected_map
                        .get(&norm_left)
                        .is_some_and(|exp_right| exp_right == &norm_right);

                pair_results.push(PairFeedback {
                    left: pair.left.clone(),
                    right: pair.right.clone(),
                    correct: is_match,
                });
            }

            let correct = seen_lefts.len() == pairs.len()
                && pair_results.len() == pairs.len()
                && pair_results.iter().all(|r| r.correct);

            Ok(EvaluationOutcome {
                correct,
                detail: FeedbackDetail::MatchPairs {
                    pair_results,
                    expected: pairs.clone(),
                },
            })
        }

        _ => Err(format!(
            "El tipo de respuesta no coincide con el ejercicio ({}).",
            prepared.source.kind.type_name()
        )),
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    use super::*;
    use crate::models::{AcceptedAnswer, MatchPair};
    use crate::parser::sample_pack;

    #[test]
    fn evaluate_fill_blank_normalization_and_variants() {
        let mut rng = StdRng::seed_from_u64(42);
        let ex = Exercise {
            id: None,
            prompt: None,
            hint: None,
            explanation: None,
            kind: ExerciseKind::FillBlank {
                sentence: "She ___ and ___.".to_string(),
                answers: vec![
                    AcceptedAnswer::Single("went".to_string()),
                    AcceptedAnswer::Multiple(vec!["bought".to_string(), "purchased".to_string()]),
                ],
                choices: None,
            },
        };
        let prepared = prepare_exercises(vec![ex], false, &mut rng).remove(0);

        let ok = evaluate_answer(
            &prepared,
            &AnswerSubmission::FillBlank {
                values: vec!["  WENT ".to_string(), "Purchased".to_string()],
            },
        )
        .unwrap();
        assert!(ok.correct);

        let partial = evaluate_answer(
            &prepared,
            &AnswerSubmission::FillBlank {
                values: vec!["went".to_string(), "buy".to_string()],
            },
        )
        .unwrap();
        assert!(!partial.correct);
        match partial.detail {
            FeedbackDetail::FillBlank { blank_results, .. } => {
                assert_eq!(blank_results, vec![true, false]);
            }
            _ => panic!("unexpected detail"),
        }
    }

    #[test]
    fn evaluate_order_words_and_distractors() {
        let mut rng = StdRng::seed_from_u64(7);
        let ex = sample_pack().exercises.remove(2);
        let prepared = prepare_exercises(vec![ex], false, &mut rng).remove(0);

        let ok = evaluate_answer(
            &prepared,
            &AnswerSubmission::OrderWords {
                words: vec![
                    "I".into(),
                    "have".into(),
                    "never".into(),
                    "been".into(),
                    "to".into(),
                    "Kyoto.".into(),
                ],
            },
        )
        .unwrap();
        assert!(ok.correct);

        let with_distractor = evaluate_answer(
            &prepared,
            &AnswerSubmission::OrderWords {
                words: vec![
                    "I".into(),
                    "have".into(),
                    "ever".into(),
                    "been".into(),
                    "to".into(),
                    "Kyoto.".into(),
                ],
            },
        )
        .unwrap();
        assert!(!with_distractor.correct);
    }

    #[test]
    fn evaluate_order_sentences_shuffled_and_partial_feedback() {
        let mut rng = StdRng::seed_from_u64(99);
        let ex = sample_pack().exercises.remove(3);
        let prepared = prepare_exercises(vec![ex], false, &mut rng).remove(0);

        let mut true_order_ids: Vec<(usize, String)> = prepared
            .sentence_id_to_true_index
            .iter()
            .map(|(id, &idx)| (idx, id.clone()))
            .collect();
        true_order_ids.sort_by_key(|(idx, _)| *idx);
        let correct_ids: Vec<String> = true_order_ids.into_iter().map(|(_, id)| id).collect();

        let ok = evaluate_answer(
            &prepared,
            &AnswerSubmission::OrderSentences {
                ordered_ids: correct_ids.clone(),
            },
        )
        .unwrap();
        assert!(ok.correct);

        let mut swapped = correct_ids;
        swapped.swap(0, 1);
        let partial = evaluate_answer(
            &prepared,
            &AnswerSubmission::OrderSentences {
                ordered_ids: swapped,
            },
        )
        .unwrap();
        assert!(!partial.correct);
        match partial.detail {
            FeedbackDetail::OrderSentences {
                position_results, ..
            } => assert_eq!(position_results, vec![false, false, true, true]),
            _ => panic!("unexpected detail"),
        }
    }

    #[test]
    fn evaluate_match_pairs_full_and_partial() {
        let mut rng = StdRng::seed_from_u64(11);
        let ex = sample_pack().exercises.remove(4);
        let prepared = prepare_exercises(vec![ex], false, &mut rng).remove(0);

        let ok = evaluate_answer(
            &prepared,
            &AnswerSubmission::MatchPairs {
                pairs: vec![
                    MatchPair {
                        left: "to borrow".into(),
                        right: "pedir prestado".into(),
                    },
                    MatchPair {
                        left: "to lend".into(),
                        right: "prestar".into(),
                    },
                    MatchPair {
                        left: "actually".into(),
                        right: "en realidad".into(),
                    },
                    MatchPair {
                        left: "currently".into(),
                        right: "actualmente".into(),
                    },
                ],
            },
        )
        .unwrap();
        assert!(ok.correct);

        let wrong = evaluate_answer(
            &prepared,
            &AnswerSubmission::MatchPairs {
                pairs: vec![
                    MatchPair {
                        left: "to borrow".into(),
                        right: "prestar".into(),
                    },
                    MatchPair {
                        left: "to lend".into(),
                        right: "pedir prestado".into(),
                    },
                    MatchPair {
                        left: "actually".into(),
                        right: "en realidad".into(),
                    },
                    MatchPair {
                        left: "currently".into(),
                        right: "actualmente".into(),
                    },
                ],
            },
        )
        .unwrap();
        assert!(!wrong.correct);
        match wrong.detail {
            FeedbackDetail::MatchPairs { pair_results, .. } => {
                let flags: Vec<bool> = pair_results.into_iter().map(|r| r.correct).collect();
                assert_eq!(flags, vec![false, false, true, true]);
            }
            _ => panic!("unexpected detail"),
        }
    }
}
