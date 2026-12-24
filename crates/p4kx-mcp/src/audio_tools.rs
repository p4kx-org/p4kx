// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router};

use crate::audio;
use crate::audio_excerpt;
use crate::audio_objects::{self, SoundbankObjectsResult};
use crate::audio_params::{
    EntitySoundsParams, ExcerptParams, MAX_NAME_LEN, SearchTriggersParams, SoundbankObjectsParams,
    SoundbankParams, TriggerParams, WemParams,
};
use crate::audio_shapes::{EntitySoundsResult, TriggerSearchResult, TriggerSoundsResult};
use crate::audio_wem;
use crate::audio_wem_shapes::{ExcerptResult, SoundbankWemsResult, WemInfoResult};
use crate::error::capped;
use crate::noted::Noted;
use crate::page::Page;
use crate::params::MAX_PATH_LEN;
use crate::picture::Sounded;
use crate::server::Server;

#[tool_router(router = audio_router, vis = "pub(crate)")]
impl Server {
    #[tool(
        description = "Search the audio triggers and Wwise events of the Archive's ATL definitions by name: search is a \
        substring or a glob with * and ?, ignoring case, matched against trigger and event names; without it every trigger \
        is listed. Each result lists the trigger, the Wwise events it posts with the soundbanks that hold them, why it \
        leads to no soundbank if so, and, only if entities is above 0, the Entities that name it (entities: how many to list; the lookup \
        reads the Record of every Entity on each call and takes seconds on a real Archive). Events are complete; at most 10 soundbanks \
        per event are listed with their totals. Paged in definition order with a cursor. The first call of a session reads \
        every ATL definition and soundbank of the Archive. Retained text is complete within the existing 256 KiB response budget; an item that cannot fit first is refused. \
        The content may be forwarded by the client to third parties; \
        game texts and media must not be redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<TriggerSearchResult>(),
        annotations(
            title = "Search audio triggers",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn search_audio_triggers(
        &self,
        Parameters(params): Parameters<SearchTriggersParams>,
    ) -> Result<Noted<TriggerSearchResult>, String> {
        self.run(move |state| {
            let search = capped(
                "search",
                params.search.as_deref().unwrap_or_default(),
                MAX_PATH_LEN,
            )?;
            let opened = state.archive(params.archive.as_deref())?;
            let listing = ("search_audio_triggers", opened.version(), search);
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            audio::search(&opened, &params, page)
        })
        .await
    }

    #[tool(
        description = "Show the audio chain of an Entity: the audio triggers its Record names (by GUID, record path or \
        class name), each with the ATL definition that defines it, the Wwise events it posts, the soundbanks that hold \
        each event, and why it leads to no soundbank if so. Paged with a cursor. resolve_audio_trigger follows a \
        trigger on to its sounds and WEM IDs. Retained text is complete within the existing 256 KiB response budget; an item that cannot fit first is refused. \
        The content may be forwarded by the client to third parties; game texts \
        and media must not be redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<EntitySoundsResult>(),
        annotations(
            title = "Get Entity sounds",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_entity_sounds(
        &self,
        Parameters(params): Parameters<EntitySoundsParams>,
    ) -> Result<Noted<EntitySoundsResult>, String> {
        self.run(move |state| {
            let entity = capped("entity", &params.entity, MAX_PATH_LEN)?;
            let opened = state.archive(params.archive.as_deref())?;
            let listing = ("get_entity_sounds", opened.version(), entity);
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            audio::entity_sounds(&opened, &params, page)
        })
        .await
    }

    #[tool(
        description = "Resolve an audio trigger to its sounds: follow each Wwise event through its actions and random, \
        sequence, switch and blend containers and list the variants reached with their soundbank, WEM ID, how the source is \
        stored, where the WEM is (embedded in a soundbank, or a loose WEM Entry for streamed sounds) and the object \
        path from the event. Localised sounds are resolved for lang, with fallback_lang where that has none. Broken \
        links and their reasons come with the first page. An optional max_visits bounds HIRC object and music track \
        source visits across the whole trigger. If it leaves references unfollowed, truncated_by_limits is true on \
        every page and counts describe the variants reached. Use the same max_visits when continuing with a cursor. \
        Returns paths, IDs, metadata and per-field original source evidence. The 256 KiB response budget includes that evidence; \
        an item that cannot fit first is refused. Aggregate provenance can report incomplete source sets. \
        The content may be forwarded by the client to third parties; game texts \
        and media must not be redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<TriggerSoundsResult>(),
        annotations(
            title = "Resolve audio trigger",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn resolve_audio_trigger(
        &self,
        Parameters(params): Parameters<TriggerParams>,
    ) -> Result<Noted<TriggerSoundsResult>, String> {
        self.run(move |state| {
            capped("trigger", &params.trigger, MAX_NAME_LEN)?;
            capped(
                "lang",
                params.lang.as_deref().unwrap_or_default(),
                MAX_NAME_LEN,
            )?;
            capped(
                "fallback_lang",
                params.fallback_lang.as_deref().unwrap_or_default(),
                MAX_NAME_LEN,
            )?;
            let opened = state.archive(params.archive.as_deref())?;
            let listing = (
                "resolve_audio_trigger",
                opened.version(),
                &params.trigger,
                &params.lang,
                &params.fallback_lang,
                params.max_visits,
            );
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            audio::resolve(&opened, &params, page)
        })
        .await
    }

    #[tool(
        description = "List the WEMs a soundbank (.bnk Entry) embeds, page by page: per WEM its ID, size, codec, \
        channels, sample rate, frame count and duration, whether it only is the prefetched start of a streamed sound \
        (whose whole file is a loose WEM Entry named by the ID) and why it cannot be read if so. Only metadata is \
        returned, with per-field original source evidence and encryption markers. The response budget includes \
        that evidence. The content may be forwarded by the client to third parties; game texts and media must \
        not be redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<SoundbankWemsResult>(),
        annotations(
            title = "List soundbank WEMs",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_soundbank_wems(
        &self,
        Parameters(params): Parameters<SoundbankParams>,
    ) -> Result<Noted<SoundbankWemsResult>, String> {
        self.run(move |state| {
            let soundbank = capped("soundbank", &params.soundbank, MAX_PATH_LEN)?;
            let opened = state.archive(params.archive.as_deref())?;
            let listing = ("list_soundbank_wems", opened.version(), soundbank);
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            let _permit = state.model().hold()?;
            audio_wem::soundbank_wems(&opened, &params, page)
        })
        .await
    }

    #[tool(
        description = "List the HIRC objects of a soundbank (.bnk Entry) in bank order, page by page, as `p4kx bnk objects \
        --json` does: per object its position, ID, type, how far the reader decodes it (decoded, undecoded, unsupported or \
        malformed, with the reason), parent and children, and for sounds, actions, containers and music segments, tracks, \
        switch containers and playlists their fields (media source, target, clips, markers, stingers, switches, playlist \
        items with nesting and loop counts, original transition rules and music switch decision trees). A switch with \
        compact targets retains its original decision nodes and groups. \
        type (e.g. music-playlist, sound, event) and id narrow the list; matched \
        counts the objects that pass, total and layouts count the whole bank, and objects the reader does not decode are \
        listed and counted, not skipped. Only structure is returned, no audio; resolve_audio_trigger resolves a trigger \
        to its sounds. The content may be forwarded by the client to third parties; game texts and media must not be \
        redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<SoundbankObjectsResult>(),
        annotations(
            title = "List soundbank objects",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_soundbank_objects(
        &self,
        Parameters(params): Parameters<SoundbankObjectsParams>,
    ) -> Result<Noted<SoundbankObjectsResult>, String> {
        self.run(move |state| {
            let soundbank = capped("soundbank", &params.soundbank, MAX_PATH_LEN)?;
            let kind = capped(
                "type",
                params.kind.as_deref().unwrap_or_default(),
                MAX_NAME_LEN,
            )?;
            let opened = state.archive(params.archive.as_deref())?;
            let listing = (
                "list_soundbank_objects",
                opened.version(),
                soundbank,
                kind,
                params.id,
            );
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            let _permit = state.model().hold()?;
            audio_objects::soundbank_objects(&opened, &params, page)
        })
        .await
    }

    #[tool(
        description = "Describe one WEM, named by wem_id or by the Entry path of a loose WEM: every place that holds it \
        (embedded in a soundbank, or a loose Entry per language; paged with a cursor) and, read from the first place that holds the whole \
        sound, its codec, channels, sample rate, frame count, duration and whether it loops. Metadata includes per-field \
        source evidence and encryption markers. Only metadata is returned. The content may be forwarded by the client \
        to third parties. Game texts and media must not be \
        redistributed.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<WemInfoResult>(),
        annotations(
            title = "Get WEM info",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_wem_info(
        &self,
        Parameters(params): Parameters<WemParams>,
    ) -> Result<Noted<WemInfoResult>, String> {
        self.run(move |state| {
            let opened = state.archive(params.archive.as_deref())?;
            let index = opened.audio_index(params.evidence);
            let listing = (
                "get_wem_info",
                opened.version(),
                params.wem_id,
                params.path.as_deref(),
            );
            let page = Page::with_evidence(
                &listing,
                params.cursor.as_deref(),
                params.limit,
                params.evidence,
            )?;
            let _permit = state.model().hold()?;
            audio_wem::info(&opened, &index, &params, page)
        })
        .await
    }

    #[tool(
        description = "Decode a short excerpt of one WEM, named by wem_id or by the Entry path of a loose WEM, and return \
        it as a 16-bit PCM WAV in an audio content block (audio/wav, base64) next to the metadata. Starts at start_seconds \
        (0 by default), lasts duration_seconds (5 by default, at most 10) and is cut where the WAV would exceed 1 MiB; \
        truncated says so whenever the excerpt is shorter than asked for. An excerpt beyond the first 64 MiB of decoded \
        audio, plug-in media and the prefetched start of a streamed sound are refused. The excerpt is for listening and analysis only: audio is game media and must not be \
        redistributed. The content may be forwarded by the client to third parties.",
        output_schema = rmcp::handler::server::tool::schema_for_output::<ExcerptResult>(),
        annotations(
            title = "Get audio excerpt",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_audio_excerpt(
        &self,
        Parameters(params): Parameters<ExcerptParams>,
    ) -> Result<Sounded<ExcerptResult>, String> {
        let done = self
            .run(move |state| {
                let opened = state.archive(params.archive.as_deref())?;
                let index = opened.audio_index(params.evidence);
                let _permit = state.model().hold()?;
                audio_excerpt::excerpt(&opened, &index, &params)
            })
            .await?;
        let (value, wav) = done.value;
        Ok(Sounded {
            value,
            wav,
            notes: done.notes,
        })
    }
}
