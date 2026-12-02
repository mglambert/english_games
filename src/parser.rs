use std::collections::HashSet;

use crate::models::{AcceptedAnswer, Exercise, ExerciseKind, ExercisePack, MatchPair};

pub const BLANK_MARKER: &str = "___";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Json,
    Toml,
    Yaml,
}

impl FileFormat {
    pub fn from_filename(filename: &str) -> Option<Self> {
        let ext = filename.rsplit('.').next()?.to_ascii_lowercase();
        match ext.as_str() {
            "json" => Some(Self::Json),
            "toml" => Some(Self::Toml),
            "yaml" | "yml" => Some(Self::Yaml),
            _ => None,
        }
    }

    pub fn from_str_param(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "json" => Some(Self::Json),
            "toml" => Some(Self::Toml),
            "yaml" | "yml" => Some(Self::Yaml),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/json; charset=utf-8",
            Self::Toml => "application/toml; charset=utf-8",
            Self::Yaml => "application/yaml; charset=utf-8",
        }
    }
}

#[derive(Debug)]
pub enum ParseError {
    UnsupportedFormat(String),
    Syntax { format: FileFormat, message: String },
    Validation(Vec<String>),
}

/// Parses an exercise pack from JSON, TOML, or YAML and validates all semantic constraints.
pub fn parse_and_validate(filename: &str, content: &str) -> Result<ExercisePack, ParseError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(ParseError::Validation(vec![
            "El archivo está vacío.".to_string(),
        ]));
    }

    let format = FileFormat::from_filename(filename).or_else(|| sniff_format(trimmed));
    let Some(format) = format else {
        return Err(ParseError::UnsupportedFormat(
            "Formato no reconocido. Usa un archivo .json, .toml, .yaml o .yml.".to_string(),
        ));
    };

    let pack: ExercisePack = match format {
        FileFormat::Json => serde_json::from_str(trimmed).map_err(|e| ParseError::Syntax {
            format,
            message: e.to_string(),
        })?,
        FileFormat::Toml => toml::from_str(trimmed).map_err(|e| ParseError::Syntax {
            format,
            message: e.to_string(),
        })?,
        FileFormat::Yaml => serde_yaml_ng::from_str(trimmed).map_err(|e| ParseError::Syntax {
            format,
            message: e.to_string(),
        })?,
    };

    validate_pack(&pack)?;
    Ok(pack)
}

fn sniff_format(content: &str) -> Option<FileFormat> {
    if content.starts_with('{') {
        Some(FileFormat::Json)
    } else if content.contains("[[exercises]]") {
        Some(FileFormat::Toml)
    } else if content.contains("exercises:") {
        Some(FileFormat::Yaml)
    } else {
        None
    }
}

pub fn validate_pack(pack: &ExercisePack) -> Result<(), ParseError> {
    let mut errors = Vec::new();

    if pack.title.trim().is_empty() {
        errors.push("El campo 'title' del paquete no puede estar vacío.".to_string());
    }

    if pack.exercises.is_empty() {
        errors.push("El archivo debe contener al menos un ejercicio en 'exercises'.".to_string());
    }

    for (idx, exercise) in pack.exercises.iter().enumerate() {
        let label = format!("Ejercicio #{} ({})", idx + 1, exercise.kind.type_name());
        validate_exercise(&label, exercise, &mut errors);
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(ParseError::Validation(errors))
    }
}

fn validate_exercise(label: &str, exercise: &Exercise, errors: &mut Vec<String>) {
    match &exercise.kind {
        ExerciseKind::FillBlank {
            sentence,
            answers,
            choices,
        } => {
            let blank_count = sentence.matches(BLANK_MARKER).count();
            if blank_count == 0 {
                errors.push(format!(
                    "{label}: 'sentence' debe incluir al menos un marcador '{BLANK_MARKER}'."
                ));
            }
            if answers.len() != blank_count {
                errors.push(format!(
                    "{label}: se encontraron {blank_count} espacios '{BLANK_MARKER}', pero se proveyeron {} respuestas.",
                    answers.len()
                ));
            }
            for (i, answer) in answers.iter().enumerate() {
                let variants = answer.variants();
                if variants.is_empty() || variants.iter().any(|v| v.trim().is_empty()) {
                    errors.push(format!(
                        "{label}: la respuesta #{} no puede estar vacía.",
                        i + 1
                    ));
                }
            }
            if let Some(opts) = choices
                && (opts.is_empty() || opts.iter().any(|c| c.trim().is_empty()))
            {
                errors.push(format!(
                    "{label}: si defines 'choices', debe contener opciones no vacías."
                ));
            }
        }
        ExerciseKind::OrderWords {
            words, distractors, ..
        } => {
            if words.len() < 2 {
                errors.push(format!(
                    "{label}: 'words' debe tener al menos 2 elementos para ordenar."
                ));
            }
            if words.iter().any(|w| w.trim().is_empty()) {
                errors.push(format!("{label}: 'words' no puede contener elementos vacíos."));
            }
            if distractors.iter().any(|d| d.trim().is_empty()) {
                errors.push(format!(
                    "{label}: 'distractors' no puede contener elementos vacíos."
                ));
            }
        }
        ExerciseKind::OrderSentences { sentences, .. } => {
            if sentences.len() < 2 {
                errors.push(format!(
                    "{label}: 'sentences' debe tener al menos 2 oraciones para ordenar un párrafo."
                ));
            }
            if sentences.iter().any(|s| s.trim().is_empty()) {
                errors.push(format!(
                    "{label}: 'sentences' no puede contener oraciones vacías."
                ));
            }
        }
        ExerciseKind::MatchPairs { pairs } => {
            if pairs.len() < 2 {
                errors.push(format!(
                    "{label}: 'pairs' debe contener al menos 2 pares."
                ));
            }
            let mut lefts = HashSet::new();
            let mut rights = HashSet::new();
            for (i, pair) in pairs.iter().enumerate() {
                let l = pair.left.trim();
                let r = pair.right.trim();
                if l.is_empty() || r.is_empty() {
                    errors.push(format!(
                        "{label}: el par #{} tiene 'left' o 'right' vacío.",
                        i + 1
                    ));
                    continue;
                }
                if !lefts.insert(l.to_lowercase()) {
                    errors.push(format!(
                        "{label}: el valor izquierdo '{l}' está repetido (puede causar ambigüedad)."
                    ));
                }
                if !rights.insert(r.to_lowercase()) {
                    errors.push(format!(
                        "{label}: el valor derecho '{r}' está repetido (puede causar ambigüedad)."
                    ));
                }
            }
        }
    }
}

/// Builds a canonical example pack exercising all 4 supported game types.
pub fn sample_pack() -> ExercisePack {
    ExercisePack {
        title: "English Essentials — Práctica Mixta".to_string(),
        description: Some(
            "Paquete de ejemplo con los 4 modos: completar, ordenar palabras, ordenar párrafo y juntar pares."
                .to_string(),
        ),
        language: Some("en".to_string()),
        shuffle_exercises: false,
        exercises: vec![
            Exercise {
                id: Some("fb-1".to_string()),
                prompt: Some("Completa los verbos en pasado simple.".to_string()),
                hint: Some("Pasado simple de 'go' y 'buy'.".to_string()),
                explanation: Some(
                    "'Go' es irregular (went) y 'buy' cambia a 'bought' (también se acepta 'purchased')."
                        .to_string(),
                ),
                kind: ExerciseKind::FillBlank {
                    sentence: "Yesterday she ___ to the local market and ___ fresh berries."
                        .to_string(),
                    answers: vec![
                        AcceptedAnswer::Single("went".to_string()),
                        AcceptedAnswer::Multiple(vec![
                            "bought".to_string(),
                            "purchased".to_string(),
                        ]),
                    ],
                    choices: Some(vec![
                        "go".to_string(),
                        "went".to_string(),
                        "bought".to_string(),
                        "buy".to_string(),
                        "gone".to_string(),
                    ]),
                },
            },
            Exercise {
                id: Some("fb-2".to_string()),
                prompt: Some("Escribe la preposición correcta.".to_string()),
                hint: Some("Usamos una preposición específica para días de la semana.".to_string()),
                explanation: Some(
                    "En inglés se usa 'on' para días concretos (on Monday) y 'at' para horas exactas."
                        .to_string(),
                ),
                kind: ExerciseKind::FillBlank {
                    sentence: "The meeting starts ___ 9:30 ___ Monday morning.".to_string(),
                    answers: vec![
                        AcceptedAnswer::Single("at".to_string()),
                        AcceptedAnswer::Single("on".to_string()),
                    ],
                    choices: None,
                },
            },
            Exercise {
                id: Some("ow-1".to_string()),
                prompt: Some("Ordena las palabras para formar la oración correcta.".to_string()),
                hint: Some("Present perfect: sujeto + have + adverbio + participio.".to_string()),
                explanation: Some(
                    "'Never' va entre el auxiliar 'have' y el participio pasado 'been'.".to_string(),
                ),
                kind: ExerciseKind::OrderWords {
                    words: vec![
                        "I".to_string(),
                        "have".to_string(),
                        "never".to_string(),
                        "been".to_string(),
                        "to".to_string(),
                        "Kyoto.".to_string(),
                    ],
                    distractors: vec!["ever".to_string()],
                    context: Some("Nunca he estado en Kioto.".to_string()),
                },
            },
            Exercise {
                id: Some("os-1".to_string()),
                prompt: Some(
                    "Ordena las oraciones para formar un párrafo coherente sobre una rutina matutina."
                        .to_string(),
                ),
                hint: Some("Fíjate en los conectores temporales: First, Then, After, Finally."
                    .to_string()),
                explanation: Some(
                    "Los conectores de secuencia marcan el orden cronológico del párrafo."
                        .to_string(),
                ),
                kind: ExerciseKind::OrderSentences {
                    context: Some("A quiet morning routine".to_string()),
                    sentences: vec![
                        "First, I wake up at seven o'clock and open the curtains.".to_string(),
                        "Then, I grind some coffee beans and brew a warm cup.".to_string(),
                        "After breakfast, I grab my coat and walk to the station.".to_string(),
                        "Finally, I arrive at the office feeling calm and focused.".to_string(),
                    ],
                },
            },
            Exercise {
                id: Some("mp-1".to_string()),
                prompt: Some("Une cada palabra o falso amigo con su significado real.".to_string()),
                hint: Some("'Actually' no significa 'actualmente'.".to_string()),
                explanation: Some(
                    "Estos pares son falsos amigos y verbos frecuentes que suelen confundirse."
                        .to_string(),
                ),
                kind: ExerciseKind::MatchPairs {
                    pairs: vec![
                        MatchPair {
                            left: "to borrow".to_string(),
                            right: "pedir prestado".to_string(),
                        },
                        MatchPair {
                            left: "to lend".to_string(),
                            right: "prestar".to_string(),
                        },
                        MatchPair {
                            left: "actually".to_string(),
                            right: "en realidad".to_string(),
                        },
                        MatchPair {
                            left: "currently".to_string(),
                            right: "actualmente".to_string(),
                        },
                    ],
                },
            },
        ],
    }
}

/// Serializes the canonical sample pack into the requested format.
pub fn render_sample(format: FileFormat) -> Result<String, String> {
    let pack = sample_pack();
    match format {
        FileFormat::Json => serde_json::to_string_pretty(&pack).map_err(|e| e.to_string()),
        FileFormat::Toml => toml::to_string_pretty(&pack).map_err(|e| e.to_string()),
        FileFormat::Yaml => serde_yaml_ng::to_string(&pack).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_roundtrip_all_formats() {
        for fmt in [FileFormat::Json, FileFormat::Toml, FileFormat::Yaml] {
            let rendered = render_sample(fmt)
                .unwrap_or_else(|e| panic!("failed to serialize {fmt:?}: {e}"));
            let filename = format!("sample.{}", fmt.extension());
            let parsed = parse_and_validate(&filename, &rendered)
                .unwrap_or_else(|e| panic!("failed to parse {fmt:?}: {e:?}\n{rendered}"));
            assert_eq!(parsed.exercises.len(), 5);
            assert_eq!(parsed.title, sample_pack().title);
        }
    }

    #[test]
    fn validation_catches_blank_mismatch() {
        let raw = r#"{
            "title": "Bad",
            "exercises": [
                { "type": "fill_blank", "sentence": "One ___ and two ___.", "answers": ["only_one"] }
            ]
        }"#;
        let err = parse_and_validate("bad.json", raw).unwrap_err();
        match err {
            ParseError::Validation(msgs) => {
                assert!(msgs.iter().any(|m| m.contains("2 espacios")));
            }
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[test]
    fn validation_catches_duplicate_pairs_and_short_lists() {
        let raw = r#"
title = "Bad TOML"

[[exercises]]
type = "order_sentences"
sentences = ["Only one sentence."]

[[exercises]]
type = "match_pairs"
pairs = [
  { left = "cat", right = "gato" },
  { left = "Cat", right = "felino" }
]
"#;
        let err = parse_and_validate("bad.toml", raw).unwrap_err();
        match err {
            ParseError::Validation(msgs) => {
                assert_eq!(msgs.len(), 2);
            }
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[test]
    fn example_files_parse_cleanly() {
        let files = [
            ("sample_english.json", include_str!("../examples/sample_english.json")),
            ("sample_english.toml", include_str!("../examples/sample_english.toml")),
            ("sample_english.yaml", include_str!("../examples/sample_english.yaml")),
        ];
        for (name, content) in files {
            let pack = parse_and_validate(name, content)
                .unwrap_or_else(|e| panic!("example {name} failed: {e:?}"));
            assert!(pack.exercises.len() >= 4, "{name} should include all 4 game types");
        }
    }
}
