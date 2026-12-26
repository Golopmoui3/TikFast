use crate::models::{FeedItem, MediaKind, ModSettings};

/// Filters feed items according to persisted moderation and playback settings.
#[derive(Debug, Clone)]
pub struct FeedFilter {
    block_ads: bool,
    block_sponsored: bool,
    block_shop: bool,
    block_live: bool,
    blocked_keywords_lower: Vec<String>,
    min_duration_ms: u64,
    max_duration_ms: u64,
}

impl FeedFilter {
    /// Creates a new filter instance from user moderation settings.
    pub fn new(settings: ModSettings) -> Self {
        let blocked_keywords_lower = settings
            .blocked_keywords
            .into_iter()
            .map(|kw| kw.trim().to_lowercase())
            .filter(|kw| !kw.is_empty())
            .collect();

        Self {
            block_ads: settings.block_ads,
            block_sponsored: settings.block_sponsored,
            block_shop: settings.block_shop,
            block_live: settings.block_live,
            blocked_keywords_lower,
            min_duration_ms: u64::from(settings.min_duration_sec).saturating_mul(1000),
            max_duration_ms: u64::from(settings.max_duration_sec).saturating_mul(1000),
        }
    }

    /// Returns `true` if `item` passes all active filter rules.
    pub fn matches(&self, item: &FeedItem) -> bool {
        if self.block_ads && item.is_ad {
            return false;
        }
        if self.block_sponsored && item.is_sponsored {
            return false;
        }
        if self.block_shop && item.is_shop {
            return false;
        }
        if self.block_live && (item.is_live || item.kind == MediaKind::Live) {
            return false;
        }

        if let (MediaKind::Video, Some(video)) = (item.kind, item.video.as_ref()) {
            if self.min_duration_ms > 0 && video.duration_ms < self.min_duration_ms {
                return false;
            }
            if self.max_duration_ms > 0 && video.duration_ms > self.max_duration_ms {
                return false;
            }
        }

        if !self.blocked_keywords_lower.is_empty() && self.contains_blocked_keyword(item) {
            return false;
        }

        true
    }

    /// Retains only items matching the active filter rules, preserving order.
    pub fn filter_items(&self, items: Vec<FeedItem>) -> Vec<FeedItem> {
        items.into_iter().filter(|item| self.matches(item)).collect()
    }

    fn contains_blocked_keyword(&self, item: &FeedItem) -> bool {
        let description_lower = item.description.to_lowercase();
        let unique_id_lower = item.author.unique_id.to_lowercase();
        let nickname_lower = item.author.nickname.to_lowercase();
        let hashtags_lower: Vec<String> = item
            .hashtags
            .iter()
            .map(|tag| tag.to_lowercase())
            .collect();

        self.blocked_keywords_lower.iter().any(|kw| {
            description_lower.contains(kw)
                || unique_id_lower.contains(kw)
                || nickname_lower.contains(kw)
                || hashtags_lower.iter().any(|tag| tag.contains(kw))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Author, CarouselItem, VideoAsset};

    fn sample_author(unique_id: &str, nickname: &str) -> Author {
        Author {
            id: "a1".to_string(),
            unique_id: unique_id.to_string(),
            nickname: nickname.to_string(),
            avatar_url: "https://example.com/avatar.jpg".to_string(),
            bio: String::new(),
            verified: false,
            follower_count: 100,
            following_count: 10,
            likes_count: 500,
            video_count: 5,
            is_following: false,
        }
    }

    fn sample_video_item(id: &str, description: &str, duration_ms: u64) -> FeedItem {
        FeedItem {
            id: id.to_string(),
            kind: MediaKind::Video,
            description: description.to_string(),
            created_at_epoch_sec: 1_700_000_000,
            author: sample_author("creator.one", "Creator One"),
            video: Some(VideoAsset {
                play_url: "https://example.com/video.mp4".to_string(),
                fallback_url: None,
                cover_url: "https://example.com/cover.jpg".to_string(),
                dynamic_cover_url: None,
                audio_url: None,
                width: 1080,
                height: 1920,
                duration_ms,
                bitrate: 2_500_000,
                codec: "h264".to_string(),
            }),
            carousel: Vec::new(),
            sound: None,
            like_count: 10,
            comment_count: 2,
            share_count: 1,
            bookmark_count: 0,
            play_count: 100,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: vec!["rust".to_string(), "coding".to_string()],
        }
    }

    fn sample_carousel_item(id: &str) -> FeedItem {
        let mut item = sample_video_item(id, "Nice photo dump", 0);
        item.kind = MediaKind::PhotoCarousel;
        item.video = None;
        item.carousel = vec![CarouselItem {
            index: 0,
            image_url: "https://example.com/slide0.jpg".to_string(),
            width: 1080,
            height: 1350,
        }];
        item
    }

    #[test]
    fn filters_ads_sponsored_shop_and_live() {
        let settings = ModSettings {
            block_ads: true,
            block_sponsored: true,
            block_shop: true,
            block_live: true,
            ..ModSettings::default()
        };
        let filter = FeedFilter::new(settings);

        let clean = sample_video_item("clean", "Hello world", 15_000);

        let mut ad = sample_video_item("ad", "Buy now", 15_000);
        ad.is_ad = true;

        let mut sponsored = sample_video_item("sponsored", "Partner post", 15_000);
        sponsored.is_sponsored = true;

        let mut shop = sample_video_item("shop", "Great gadget", 15_000);
        shop.is_shop = true;

        let mut live_flag = sample_video_item("live_flag", "Streaming", 15_000);
        live_flag.is_live = true;

        let mut live_kind = sample_video_item("live_kind", "Live room", 15_000);
        live_kind.kind = MediaKind::Live;

        let kept = filter.filter_items(vec![clean, ad, sponsored, shop, live_flag, live_kind]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "clean");
    }

    #[test]
    fn allows_flagged_items_when_disabled() {
        let settings = ModSettings {
            block_ads: false,
            block_sponsored: false,
            block_shop: false,
            block_live: false,
            ..ModSettings::default()
        };
        let filter = FeedFilter::new(settings);

        let mut item = sample_video_item("all", "Everything", 15_000);
        item.is_ad = true;
        item.is_sponsored = true;
        item.is_shop = true;
        item.is_live = true;
        item.kind = MediaKind::Live;

        assert!(filter.matches(&item));
    }

    #[test]
    fn filters_keywords_case_insensitively_across_fields() {
        let settings = ModSettings {
            blocked_keywords: vec![
                "  CRYPTO  ".to_string(),
                String::new(),
                "SpamTag".to_string(),
                "shady.user".to_string(),
                "clickbait nick".to_string(),
            ],
            ..ModSettings::default()
        };
        let filter = FeedFilter::new(settings);

        let desc_match = sample_video_item("1", "Best crypto tips!", 12_000);

        let mut tag_match = sample_video_item("2", "Normal title", 12_000);
        tag_match.hashtags.push("#spamtag".to_string());

        let mut uid_match = sample_video_item("3", "Normal title", 12_000);
        uid_match.author.unique_id = "SHADY.USER_99".to_string();

        let mut nick_match = sample_video_item("4", "Normal title", 12_000);
        nick_match.author.nickname = "The Clickbait Nick!".to_string();

        let clean = sample_video_item("5", "Pure Rust async guide", 12_000);

        let kept = filter.filter_items(vec![desc_match, tag_match, uid_match, nick_match, clean]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, "5");
    }

    #[test]
    fn filters_video_duration_without_affecting_carousels() {
        let settings = ModSettings {
            min_duration_sec: 10,
            max_duration_sec: 60,
            ..ModSettings::default()
        };
        let filter = FeedFilter::new(settings);

        let too_short = sample_video_item("short", "Quick clip", 9_999);
        let exact_min = sample_video_item("min", "Ten sec", 10_000);
        let exact_max = sample_video_item("max", "Sixty sec", 60_000);
        let too_long = sample_video_item("long", "Long video", 60_001);
        let carousel = sample_carousel_item("carousel");

        let kept = filter.filter_items(vec![too_short, exact_min, exact_max, too_long, carousel]);
        let ids: Vec<&str> = kept.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["min", "max", "carousel"]);
    }
}
