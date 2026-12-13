//! Collect a single explicit search on its worker. Publish omissions together
//! with the rows so a slow query cannot leave a warning on its replacement.
use crate::projection::SearchRows;
use gust_core::grep::{grep_with_report, ContentSearchLimit, ContentSearchState};
use gust_core::search::{SearchLimit, SearchQuery, SearchScope, SearchSession, SearchState};
use gust_core::CancelToken;

pub fn collect(
    scope: SearchScope,
    needle: String,
    content: bool,
    cancel: &CancelToken,
) -> (SearchRows, &'static str) {
    if content {
        let report = grep_with_report(&scope, &needle, cancel, |_| {});
        let stats = report.stats;
        let notice = match report.state {
            ContentSearchState::InvalidQuery(_) => "Try a shorter search",
            ContentSearchState::Limited(ContentSearchLimit::Hits) => "Result limit reached",
            ContentSearchState::Limited(ContentSearchLimit::Bytes) => "Search size limit reached",
            ContentSearchState::Limited(ContentSearchLimit::Entries) => "File limit reached",
            _ if stats.entry_errors > 0 || stats.read_errors > 0 => "Some files could not be read",
            _ if stats.file_byte_limits > 0 => "Only part of large files was searched",
            _ if stats.depth_pruned > 0 => "Deeper folders were skipped",
            _ if stats.device_pruned > 0 => "Other drives were skipped",
            _ => "",
        };
        let paths = report.hits.into_iter().map(|h| h.hit.path).collect();
        (SearchRows::Content(paths), notice)
    } else {
        let mut session = SearchSession::new(scope, Default::default());
        session.set_query(SearchQuery::filename(needle));
        let result = session.finish(cancel);
        let notice = match result.report.state {
            SearchState::Failed(_) => "This folder could not be searched",
            SearchState::Limited(SearchLimit::Results) => "Result limit reached",
            SearchState::Limited(SearchLimit::Depth) => "Deeper folders were skipped",
            SearchState::Limited(_) => "Search limit reached",
            SearchState::Partial => "Some items could not be read",
            _ if result.report.stats.device_pruned > 0 => "Other drives were skipped",
            _ if result.report.stats.generated_pruned > 0 => "Generated folders were skipped",
            _ => "",
        };
        (SearchRows::Names(result.entries), notice)
    }
}
