//! Paging a viewer tab (`ui::viewer_paging`): its one tile shows another medium of its list, and the tab is named after it.

use super::ViewerTabManager;
use crate::viewer::error::ViewerError;
use crate::viewer::multiview::follow::Wanted;
use crate::viewer::multiview::instance::SharedInstance;
use crate::viewer::tab_item::TabTitleFormatter;
use crate::viewer::types::TabId;
use rustview_core::library::loose;
use rustview_core::library::models::MediaId;
use rustview_core::media::MediaType;

/// What paging a tab did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paged {
    /// The tab shows the medium now (or showed it already).
    Shown,
    /// The tab is gone, or shows several media.
    NoSoloTab,
    /// Its medium is sticky: it stays.
    Sticky,
}

impl ViewerTabManager {
    /// The Multiview of the tab `tab_id`.
    pub fn tab_instance(&self, tab_id: TabId) -> Option<SharedInstance> {
        self.tabs.read().get(tab_id).map(|tab| tab.multiview.instance.clone())
    }

    /// Shows `media_id` in the tab `tab_id` in place of its one medium: the tile is replaced like a Multiview that follows the
    /// Browse selection replaces it (a video's player is reused), and the tab takes the new file's name.
    pub fn page_tab(&self, tab_id: TabId, media_id: MediaId) -> Result<Paged, ViewerError> {
        let Some(instance) = self.tab_instance(tab_id) else {
            return Ok(Paged::NoSoloTab);
        };
        let (record, path) = self.record_and_path(media_id)?;
        {
            let mut mv = instance.lock();
            match mv.solo_tile() {
                Some((current, _, _)) if current == media_id => return Ok(Paged::Shown),
                Some((_, _, true)) => return Ok(Paged::Sticky),
                Some(_) => {}
                None => return Ok(Paged::NoSoloTab),
            }
            let wanted = [Wanted {
                id: media_id,
                is_video: record.media_type == MediaType::Video,
            }];
            let plan = mv.plan_follow(&wanted);
            mv.apply_follow(&plan, vec![Some(Self::solo_seed(&record, &path))]);
            if let Some(text) = loose::get(media_id).and_then(|medium| medium.failure()) {
                mv.member_unshowable(media_id, &text);
            }
        }
        let mut tabs = self.tabs.write();
        let title = TabTitleFormatter::allocate_tab_title(tabs.all(), media_id, &record.filename);
        if let Some(tab) = tabs.get_mut(tab_id) {
            tab.title = title;
            tab.set_solo_identity(record, path);
        }
        tracing::info!(
            tab_id,
            media_id,
            "[ViewerTabManager: Page] The viewer tab shows another file"
        );
        Ok(Paged::Shown)
    }
}
