pub mod eval;
pub mod schema;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::facts::SemVer;
use crate::kb::eval::{KbEvalContext, matches_rule};
use crate::kb::schema::{
    KbDocument, KbRule, Predicate, PredicateAtom, RuleEffect, SUPPORTED_KB_SCHEMA_VERSION,
    SymptomSpec,
};

pub const DEFAULT_KB_TOML: &str = include_str!("../../data/default-kb.toml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KbError {
    ParseError(String),
    UnsupportedSchemaVersion { found: u32, expected: u32 },
    InvalidMinRustqVersion(String),
    IncompatibleRustqVersion { required: String, current: String },
    EmptyRuleId,
    DuplicateRuleId(String),
    EmptyEffects { rule_id: String },
    NonPositiveWeight { rule_id: String, value: i16 },
    InvalidSemVer { rule_id: String, raw: String },
    EmptySymptomSignals { rule_id: String },
    EmptySymptomPattern { rule_id: String },
    EmptySymptomSummaryKey { rule_id: String },
    ZeroBootStallThreshold { rule_id: String },
}

impl fmt::Display for KbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParseError(msg) => write!(f, "failed to parse compat KB TOML: {msg}"),
            Self::UnsupportedSchemaVersion { found, expected } => {
                write!(
                    f,
                    "unsupported KB schema_version {found} (expected {expected})"
                )
            }
            Self::InvalidMinRustqVersion(raw) => {
                write!(f, "invalid KB min_rustq_version: '{raw}'")
            }
            Self::IncompatibleRustqVersion { required, current } => {
                write!(
                    f,
                    "KB requires RustQ version >= {required}, but current version is {current}"
                )
            }
            Self::EmptyRuleId => write!(f, "KB rule id cannot be empty"),
            Self::DuplicateRuleId(id) => write!(f, "duplicate KB rule id: '{id}'"),
            Self::EmptyEffects { rule_id } => {
                write!(
                    f,
                    "KB rule '{rule_id}' must declare at least one effect or symptom"
                )
            }
            Self::NonPositiveWeight { rule_id, value } => {
                write!(
                    f,
                    "KB rule '{rule_id}' has non-positive penalty/bonus weight: {value}"
                )
            }
            Self::InvalidSemVer { rule_id, raw } => {
                write!(
                    f,
                    "KB rule '{rule_id}' contains invalid SemVer predicate: '{raw}'"
                )
            }
            Self::EmptySymptomSignals { rule_id } => {
                write!(
                    f,
                    "KB rule '{rule_id}' symptom must declare at least one observable signal"
                )
            }
            Self::EmptySymptomPattern { rule_id } => {
                write!(
                    f,
                    "KB rule '{rule_id}' symptom contains an empty or whitespace-only pattern"
                )
            }
            Self::EmptySymptomSummaryKey { rule_id } => {
                write!(f, "KB rule '{rule_id}' symptom summary_key cannot be empty")
            }
            Self::ZeroBootStallThreshold { rule_id } => {
                write!(
                    f,
                    "KB rule '{rule_id}' symptom boot_stall_after_secs must be greater than 0"
                )
            }
        }
    }
}

impl std::error::Error for KbError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KbRegistry {
    rules: Vec<KbRule>,
}

impl Default for KbRegistry {
    fn default() -> Self {
        Self::embedded()
    }
}

impl KbRegistry {
    /// Loads the embedded default knowledge base compiled into the crate.
    pub fn embedded() -> Self {
        Self::from_toml(DEFAULT_KB_TOML)
            .expect("embedded default-kb.toml must satisfy static KB validation")
    }

    /// Parses and statically validates a KB TOML document against the current crate version.
    pub fn from_toml(toml_str: &str) -> Result<Self, KbError> {
        let current = SemVer::parse(env!("CARGO_PKG_VERSION")).unwrap_or(SemVer::new(0, 1, 0));
        Self::from_toml_for_version(toml_str, current)
    }

    /// Parses and statically validates a KB TOML document against an explicit RustQ version.
    pub fn from_toml_for_version(
        toml_str: &str,
        current_rustq_version: SemVer,
    ) -> Result<Self, KbError> {
        let doc: KbDocument =
            toml::from_str(toml_str).map_err(|err| KbError::ParseError(err.to_string()))?;
        validate_document(&doc, current_rustq_version)?;
        Ok(Self { rules: doc.rules })
    }

    /// Merges multiple validated KB layers in priority order (later layers override earlier rules by `id`).
    pub fn merge_layers(layers: &[KbRegistry]) -> Self {
        let mut merged: BTreeMap<String, KbRule> = BTreeMap::new();
        for layer in layers {
            for rule in &layer.rules {
                merged.insert(rule.id.clone(), rule.clone());
            }
        }
        Self {
            rules: merged.into_values().collect(),
        }
    }

    pub fn rules(&self) -> &[KbRule] {
        &self.rules
    }

    /// Evaluates all rules against the given context and returns matched rules in deterministic order.
    pub fn matched_rules<'a>(&'a self, ctx: &KbEvalContext<'_>) -> Vec<&'a KbRule> {
        self.rules
            .iter()
            .filter(|rule| matches_rule(rule, ctx))
            .collect()
    }
}

fn validate_document(doc: &KbDocument, current_rustq_version: SemVer) -> Result<(), KbError> {
    if doc.schema_version != SUPPORTED_KB_SCHEMA_VERSION {
        return Err(KbError::UnsupportedSchemaVersion {
            found: doc.schema_version,
            expected: SUPPORTED_KB_SCHEMA_VERSION,
        });
    }

    if let Some(raw_min) = &doc.min_rustq_version {
        let trimmed = raw_min.trim();
        let required = SemVer::parse(trimmed)
            .ok_or_else(|| KbError::InvalidMinRustqVersion(raw_min.clone()))?;
        if required > current_rustq_version {
            return Err(KbError::IncompatibleRustqVersion {
                required: required.to_string(),
                current: current_rustq_version.to_string(),
            });
        }
    }

    let mut seen_ids = BTreeSet::new();
    for rule in &doc.rules {
        let id = rule.id.trim();
        if id.is_empty() {
            return Err(KbError::EmptyRuleId);
        }
        if !seen_ids.insert(id.to_string()) {
            return Err(KbError::DuplicateRuleId(id.to_string()));
        }
        if rule.effects.is_empty() && rule.symptom.is_none() {
            return Err(KbError::EmptyEffects {
                rule_id: id.to_string(),
            });
        }
        if let Some(when) = &rule.when {
            validate_predicate(id, when)?;
        }
        for effect in &rule.effects {
            match effect {
                RuleEffect::PenalizeCpuModels { penalty, .. } if *penalty <= 0 => {
                    return Err(KbError::NonPositiveWeight {
                        rule_id: id.to_string(),
                        value: *penalty,
                    });
                }
                RuleEffect::BonusCpuModel { bonus, .. } if *bonus <= 0 => {
                    return Err(KbError::NonPositiveWeight {
                        rule_id: id.to_string(),
                        value: *bonus,
                    });
                }
                _ => {}
            }
        }
        if let Some(symptom) = &rule.symptom {
            validate_symptom(id, symptom)?;
        }
    }
    Ok(())
}

fn validate_symptom(rule_id: &str, symptom: &SymptomSpec) -> Result<(), KbError> {
    let has_signal = !symptom.fatal_stderr_any.is_empty()
        || !symptom.stderr_contains_any.is_empty()
        || !symptom.stdout_contains_any.is_empty()
        || symptom.boot_stall_after_secs.is_some();

    if !has_signal {
        return Err(KbError::EmptySymptomSignals {
            rule_id: rule_id.to_string(),
        });
    }

    if symptom.boot_stall_after_secs == Some(0) {
        return Err(KbError::ZeroBootStallThreshold {
            rule_id: rule_id.to_string(),
        });
    }

    if symptom.summary_key.trim().is_empty() {
        return Err(KbError::EmptySymptomSummaryKey {
            rule_id: rule_id.to_string(),
        });
    }

    for pattern in symptom
        .fatal_stderr_any
        .iter()
        .chain(symptom.stderr_contains_any.iter())
        .chain(symptom.stdout_contains_any.iter())
    {
        if pattern.trim().is_empty() {
            return Err(KbError::EmptySymptomPattern {
                rule_id: rule_id.to_string(),
            });
        }
    }

    Ok(())
}

fn validate_predicate(rule_id: &str, predicate: &Predicate) -> Result<(), KbError> {
    match predicate {
        Predicate::All { all } => {
            for p in all {
                validate_predicate(rule_id, p)?;
            }
            Ok(())
        }
        Predicate::Any { any } => {
            for p in any {
                validate_predicate(rule_id, p)?;
            }
            Ok(())
        }
        Predicate::Not { not } => validate_predicate(rule_id, not),
        Predicate::Atom(PredicateAtom::QemuVersionGte(raw))
        | Predicate::Atom(PredicateAtom::QemuVersionLt(raw)) => {
            if SemVer::parse(raw).is_none() {
                return Err(KbError::InvalidSemVer {
                    rule_id: rule_id.to_string(),
                    raw: raw.clone(),
                });
            }
            Ok(())
        }
        Predicate::Atom(_) => Ok(()),
    }
}
