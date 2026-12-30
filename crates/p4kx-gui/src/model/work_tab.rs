// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::Model;
use crate::forge_cache::ForgeCache;
use crate::query::Trigger;
use crate::{ComparisonTab, LocalizationTab, QueryTab, TagsTab};

/// A tab of the work surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WorkTab {
    /// Browsing the open Archive.
    #[default]
    Archive,
    /// Comparing two Archives.
    Comparison,
    /// Running Queries over the DataForge of the open Archive.
    Query,
    /// Looking up the localisation keys and texts of the open Archive.
    Localization,
    /// Browsing the tag tree of the DataForge of the open Archive.
    Tags,
    /// Searching the contents of the open Archive.
    Search,
    /// Picking a ship, vehicle or weapon of the open Archive to export with its Loadout.
    Entities,
    /// Listing and playing the sounds of the Entities of the open Archive.
    Sounds,
    /// Composing a Character of a body, a head and pieces of armour, and exporting it.
    Characters,
    /// Drawing the GFx movies and the ship screens of the open Archive as pictures.
    Ui,
}

impl WorkTab {
    /// Returns whether the tab reads Entries of the open Archive, which a DataForge file has
    /// none of.
    #[must_use]
    pub const fn needs_entries(self) -> bool {
        matches!(
            self,
            Self::Localization
                | Self::Search
                | Self::Entities
                | Self::Sounds
                | Self::Characters
                | Self::Ui
        )
    }
}

impl Model {
    /// Returns whether what is open is a DataForge file instead of an Archive.
    #[must_use]
    pub fn is_dataforge_file(&self) -> bool {
        self.browser
            .as_ref()
            .is_some_and(|browser| browser.archive_index().is_dataforge_file())
    }

    /// Returns the tab the work surface shows.
    #[must_use]
    pub const fn work_tab(&self) -> WorkTab {
        self.work_tab
    }

    /// Shows `tab` in the work surface, pausing a sound when it leaves the tab it plays in.
    pub fn set_work_tab(&mut self, tab: WorkTab) {
        if self.work_tab != tab {
            self.details_requested = false;
            self.pause_playback();
        }
        self.work_tab = tab;
    }

    pub(crate) const fn request_details(&mut self) {
        self.details_requested = true;
    }

    pub(crate) fn take_details_request(&mut self) -> bool {
        std::mem::take(&mut self.details_requested)
    }

    /// Returns the Comparison tab.
    #[must_use]
    pub const fn comparison(&self) -> &ComparisonTab {
        &self.comparison
    }

    /// Returns the Comparison tab for changes.
    pub const fn comparison_mut(&mut self) -> &mut ComparisonTab {
        &mut self.comparison
    }

    /// Returns the Query tab.
    #[must_use]
    pub const fn query(&self) -> &QueryTab {
        &self.query
    }

    /// Returns the Query tab for changes.
    pub const fn query_mut(&mut self) -> &mut QueryTab {
        &mut self.query
    }

    /// Runs the Query text of the Query tab over the DataForge of the open Archive off the UI
    /// thread, calling `wake` from it as it advances and once it ended; returns whether it
    /// started. Nothing runs without an open Archive or while a Query runs.
    pub fn run_query(&mut self, wake: impl Fn() + Send + Sync + 'static) -> bool {
        let Some(browser) = &self.browser else {
            return false;
        };
        self.query.run(browser.shared_index(), wake)
    }

    /// Puts the saved Query at `index` into the editor and runs it, as [`Self::run_query`] does;
    /// returns whether it started. Nothing changes while a Query runs.
    pub fn run_saved(&mut self, index: usize, wake: impl Fn() + Send + Sync + 'static) -> bool {
        if self.query.is_running() || !self.query.load_saved(index) {
            return false;
        }
        self.run_query(wake)
    }

    /// Starts reading the names the Query editor completes from the DataForge of the open
    /// Archive, once per Archive, calling `wake` once they are read. The names are kept in the
    /// DataForge cache of the Archive, which every other consumer of DataForge shares.
    pub fn prepare_query_completion(&self, wake: impl Fn() + Send + 'static) {
        if let Some(browser) = &self.browser {
            ForgeCache::prepare_schema(browser.shared_index(), wake);
        }
    }

    /// Returns whether the names of the open Archive are missing and nothing tried to read them
    /// since the DataForge cache was last cleared, so a failed build is tried again once.
    pub(crate) fn query_completion_unprepared(&self) -> bool {
        self.browser
            .as_ref()
            .is_some_and(|browser| browser.shared_index().forge().schema_unattempted())
    }

    /// Works out the names the Query editor offers at byte `cursor` of its text.
    pub(crate) fn update_query_completion(&mut self, cursor: usize, trigger: Trigger) {
        let schema = self
            .browser
            .as_ref()
            .and_then(|browser| browser.shared_index().forge().schema());
        let (text, completion) = self.query.editing();
        completion.update(schema.as_deref(), (text, cursor), trigger);
    }

    /// Returns the localisation tab.
    #[must_use]
    pub const fn localization(&self) -> &LocalizationTab {
        &self.localization
    }

    /// Returns the localisation tab for changes.
    pub const fn localization_mut(&mut self) -> &mut LocalizationTab {
        &mut self.localization
    }

    /// Starts reading the `global.ini` files of the open Archive off the UI thread, calling
    /// `wake` from it once it ended; returns whether it started. Nothing starts without an
    /// open Archive or when the texts are read or being read.
    pub fn load_localization(&mut self, wake: impl Fn() + Send + 'static) -> bool {
        let Some(browser) = &self.browser else {
            return false;
        };
        self.localization.load(browser.shared_index(), wake)
    }

    /// Returns the Tags tab.
    #[must_use]
    pub const fn tags(&self) -> &TagsTab {
        &self.tags
    }

    /// Returns the Tags tab for changes.
    pub const fn tags_mut(&mut self) -> &mut TagsTab {
        &mut self.tags
    }

    /// Starts reading the tag tree of the open Archive off the UI thread, calling `wake` from it
    /// once it ended; returns whether it started. Nothing starts without an open Archive or when
    /// the tags are read or being read.
    pub fn load_tags(&mut self, wake: impl Fn() + Send + 'static) -> bool {
        let Some(browser) = &self.browser else {
            return false;
        };
        self.tags.load(browser.shared_index(), wake)
    }
}
