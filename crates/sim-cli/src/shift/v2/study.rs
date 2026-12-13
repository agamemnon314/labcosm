//! Optional, versioned policy treatments. The default path has no study state.
use super::*;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub(super) enum Treatment {
    A01,
    A02,
    A03,
    A04,
    A05,
    A06,
    A07,
    A08,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Study {
    version: String,
    #[serde(default)]
    ablate: Vec<Treatment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<CalendarPolicy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organization: Vec<Scope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
}

impl Study {
    pub(super) fn default_treatments(&self) -> bool {
        self.ablate.is_empty()
    }
    pub fn load(file: &String) -> Result<Self, String> {
        let settings: Self =
            serde_json::from_str(&read(Path::new(file))?).map_err(|e| e.to_string())?;
        if settings.version != "autonomy-study-v1"
            || settings.ablate.iter().collect::<Set<_>>().len() != settings.ablate.len()
        {
            return Err("invalid study version or duplicate intervention".into());
        }
        Ok(settings)
    }
}
impl State {
    pub(super) fn ablates(&self, treatment: Treatment) -> bool {
        self.study
            .as_ref()
            .is_some_and(|s| s.ablate.contains(&treatment))
    }
}
