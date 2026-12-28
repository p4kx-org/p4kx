// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::archive_animation_path;
use p4kx_extraction::model::animation_path::{PatternError, Wildcard, directory_key};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "AnimationWildcardFamily")]
pub(crate) enum Family {
    Caf,
    Aim,
    BlendSpace,
    CombinedSpace,
}

impl Family {
    const fn of(extension: &str) -> Option<Self> {
        if extension.eq_ignore_ascii_case("caf") {
            Some(Self::Caf)
        } else if extension.eq_ignore_ascii_case("aim") {
            Some(Self::Aim)
        } else if extension.eq_ignore_ascii_case("bspace") {
            Some(Self::BlendSpace)
        } else if extension.eq_ignore_ascii_case("comb") {
            Some(Self::CombinedSpace)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Scope<'source> {
    Missing,
    Malformed,
    Reset,
    Authored(&'source str),
}

impl<'source> Scope<'source> {
    fn folder(self) -> Result<&'source str, Unexpanded> {
        match self {
            Self::Missing => Err(Unexpanded::MissingFilepath),
            Self::Malformed => Err(Unexpanded::MalformedFilepath),
            Self::Reset => Err(Unexpanded::ResetFilepath),
            Self::Authored(path) => Ok(path.trim_end_matches(['/', '\\'])),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "AnimationWildcardUnexpandedReason")]
pub(crate) enum Unexpanded {
    UnsupportedPattern,
    MissingFilepath,
    MalformedFilepath,
    ResetFilepath,
    InvalidFilepath,
}

#[derive(Debug)]
pub(crate) struct Rule<'source> {
    matcher: Wildcard,
    alias_prefix: &'source str,
    family: Family,
}

impl<'source> Rule<'source> {
    pub(crate) fn parse(
        name: &'source str,
        path: &'source str,
        scope: Scope<'_>,
    ) -> Result<Self, Unexpanded> {
        let family = path
            .rsplit_once('.')
            .and_then(|(_, ext)| Family::of(ext))
            .ok_or(Unexpanded::UnsupportedPattern)?;
        let folder = scope.folder();
        let (matcher, alias_prefix) =
            Wildcard::parse(name, path, folder.ok()).map_err(|error| match error {
                PatternError::UnsupportedPattern => Unexpanded::UnsupportedPattern,
                PatternError::InvalidFilepath => Unexpanded::InvalidFilepath,
                PatternError::MissingFolder => folder.err().unwrap_or(Unexpanded::MissingFilepath),
            })?;
        Ok(Self {
            matcher,
            alias_prefix,
            family,
        })
    }

    pub(crate) const fn family(&self) -> Family {
        self.family
    }

    pub(crate) const fn uses_scope(&self) -> bool {
        self.matcher.uses_scope()
    }

    pub(crate) fn alias(&self, captured: &str) -> String {
        format!("{}{captured}", self.alias_prefix)
    }

    pub(crate) fn folder(&self) -> &str {
        self.matcher.folder()
    }

    pub(crate) fn includes_folder(&self, folder: &str) -> bool {
        self.matcher.includes_folder(folder)
    }

    pub(crate) fn capture<'entry>(&self, path: &'entry str) -> Option<&'entry str> {
        let file = path.rsplit(['/', '\\']).next()?;
        let (stem, extension) = file.rsplit_once('.')?;
        if stem.is_empty() || Family::of(extension)? != self.family {
            return None;
        }
        self.matcher.capture(stem)
    }
}

pub(crate) fn candidate_folder(path: &str) -> Option<String> {
    let (root, _) = path.split_once(['/', '\\'])?;
    if !root.eq_ignore_ascii_case("data") {
        return None;
    }
    let file = path.rsplit(['/', '\\']).next()?;
    let (stem, extension) = file.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    Family::of(extension)?;
    archive_animation_path(path).map(directory_key)
}

#[cfg(test)]
mod tests {
    use super::{Family, Rule, Scope, Unexpanded, candidate_folder};

    #[test]
    fn capture_uses_only_the_wildcarded_filename_stem_and_original_case() {
        let rule = Rule::parse(
            "Test_*",
            r"TestFolder\HighJump_*.caf",
            Scope::Authored(r"Animations\Human\"),
        )
        .expect("documented CAF pattern");
        assert_eq!(rule.family(), Family::Caf);
        assert!(rule.uses_scope());
        let actual = r"Data/Animations/HUMAN\TestFolder\highJUMP_Étage.CAF";
        let folder = candidate_folder(actual).expect("safe candidate folder");
        assert!(rule.includes_folder(&folder));
        assert_eq!(
            rule.alias(rule.capture(actual).expect("matching CAF")),
            "Test_Étage"
        );
        assert!(!rule.includes_folder("data/animations/human/testfolder/deeper/"));
        assert!(rule.capture("HighJump_02.BSPACE").is_none());
        assert!(rule.capture("highJUMPing.caf").is_none());
    }

    #[test]
    fn loose_aim_registration_keeps_the_extension_distinct() {
        let rule = Rule::parse("*", "*/*.aim", Scope::Authored("Animations/Actor"))
            .expect("recursive pose pattern");
        assert_eq!(rule.family(), Family::Aim);
        assert!(rule.includes_folder("data/animations/actor/poses/"));
        assert_eq!(rule.capture("Pose.AIM"), Some("Pose"));
        assert_eq!(rule.capture("Pose.caf"), None);
    }

    #[test]
    fn terminal_directory_star_includes_the_base_and_nested_folders() {
        let rule = Rule::parse(
            "_*",
            r"lmg\*\*.COMB",
            Scope::Authored("Data/Animations/Actor"),
        )
        .expect("documented recursive pattern");
        assert_eq!(rule.family(), Family::CombinedSpace);
        assert_eq!(rule.folder(), "data/animations/actor/lmg/");
        assert!(rule.includes_folder(rule.folder()));
        assert!(rule.includes_folder("data/animations/actor/lmg/turns/slow/"));
        assert!(!rule.includes_folder("data/animations/actor/lmg-other/"));
        assert_eq!(
            rule.alias(rule.capture("MoveTurn.COMB").expect("matching COMB")),
            "_MoveTurn"
        );
    }

    #[test]
    fn rooted_patterns_ignore_scope_and_invalid_inputs_keep_their_reason() {
        let rooted = Rule::parse("*", r"Animations\*.bspace", Scope::Malformed)
            .expect("rooted blend-space pattern");
        assert_eq!(rooted.family(), Family::BlendSpace);
        assert!(!rooted.uses_scope());
        assert_eq!(rooted.folder(), "data/animations/");
        for (scope, reason) in [
            (Scope::Missing, Unexpanded::MissingFilepath),
            (Scope::Malformed, Unexpanded::MalformedFilepath),
            (Scope::Reset, Unexpanded::ResetFilepath),
            (
                Scope::Authored("Data/../Animations"),
                Unexpanded::InvalidFilepath,
            ),
        ] {
            assert_eq!(Rule::parse("*", "*.caf", scope).unwrap_err(), reason);
        }
        for path in [
            "*/lmg/*.caf",
            "../*.caf",
            "*.?af",
            "*high*.caf",
            "high?.caf",
        ] {
            assert_eq!(
                Rule::parse("*", path, Scope::Authored("Animations")).unwrap_err(),
                Unexpanded::UnsupportedPattern,
            );
        }
        assert!(candidate_folder("Data/Animations/../Drive.caf").is_none());
    }
}
