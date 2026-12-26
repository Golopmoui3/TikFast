pub mod mock;
pub mod web_api;

use async_trait::async_trait;
use tikfast_core::models::{
    AuthorProfilePage, CommentsPage, FeedPage, ProviderError, SearchResult, SearchTab,
};

pub use mock::MockFixtureProvider;
pub use web_api::{build_http_client, parse_feed_json, parse_json_ld_video, WebApiProvider};

/// Unified async content provider abstraction for TikFast.
#[async_trait]
pub trait FeedProvider: Send + Sync {
    async fn fetch_fyp(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError>;
    async fn fetch_following(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError>;
    async fn search(
        &self,
        query: &str,
        tab: SearchTab,
        cursor: Option<&str>,
    ) -> Result<SearchResult, ProviderError>;
    async fn fetch_profile(
        &self,
        unique_id: &str,
        cursor: Option<&str>,
    ) -> Result<AuthorProfilePage, ProviderError>;
    async fn fetch_comments(
        &self,
        item_id: &str,
        cursor: Option<&str>,
    ) -> Result<CommentsPage, ProviderError>;
}
