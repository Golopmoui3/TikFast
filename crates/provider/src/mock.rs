use async_trait::async_trait;
use tikfast_core::models::{
    Author, AuthorProfilePage, CarouselItem, Comment, CommentsPage, FeedItem, FeedPage, MediaKind,
    ProviderError, SearchResult, SearchTab, SoundInfo, VideoAsset,
};

use crate::FeedProvider;

/// Offline fixture provider for instant UI development, demos, and deterministic tests.
#[derive(Debug, Clone)]
pub struct MockFixtureProvider {
    items: Vec<FeedItem>,
}

impl Default for MockFixtureProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl MockFixtureProvider {
    pub fn new() -> Self {
        Self {
            items: build_fixtures(),
        }
    }
}

#[async_trait]
impl FeedProvider for MockFixtureProvider {
    async fn fetch_fyp(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError> {
        let offset = parse_cursor(cursor);
        let page_size = 5;
        let slice: Vec<FeedItem> = self
            .items
            .iter()
            .skip(offset)
            .take(page_size)
            .cloned()
            .collect();
        let next_offset = offset + slice.len();
        let has_more = next_offset < self.items.len();

        Ok(FeedPage {
            items: slice,
            next_cursor: has_more.then(|| next_offset.to_string()),
            has_more,
        })
    }

    async fn fetch_following(&self, cursor: Option<&str>) -> Result<FeedPage, ProviderError> {
        let offset = parse_cursor(cursor);
        let following: Vec<FeedItem> = self
            .items
            .iter()
            .filter(|item| item.author.is_following)
            .cloned()
            .collect();
        let page_size = 5;
        let slice: Vec<FeedItem> = following
            .iter()
            .skip(offset)
            .take(page_size)
            .cloned()
            .collect();
        let next_offset = offset + slice.len();
        let has_more = next_offset < following.len();

        Ok(FeedPage {
            items: slice,
            next_cursor: has_more.then(|| next_offset.to_string()),
            has_more,
        })
    }

    async fn search(
        &self,
        query: &str,
        tab: SearchTab,
        _cursor: Option<&str>,
    ) -> Result<SearchResult, ProviderError> {
        let q = query.trim().to_lowercase();
        let matching_videos: Vec<FeedItem> = self
            .items
            .iter()
            .filter(|item| {
                q.is_empty()
                    || item.description.to_lowercase().contains(&q)
                    || item.author.unique_id.to_lowercase().contains(&q)
                    || item.author.nickname.to_lowercase().contains(&q)
                    || item.hashtags.iter().any(|h| h.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();

        let mut authors = Vec::new();
        for item in &matching_videos {
            if !authors.iter().any(|a: &Author| a.id == item.author.id) {
                authors.push(item.author.clone());
            }
        }

        let mut sounds = Vec::new();
        for item in &matching_videos {
            if let Some(sound) = &item.sound {
                if !sounds.iter().any(|s: &SoundInfo| s.id == sound.id) {
                    sounds.push(sound.clone());
                }
            }
        }

        Ok(SearchResult {
            query: query.to_string(),
            tab,
            videos: if tab == SearchTab::Videos {
                matching_videos
            } else {
                Vec::new()
            },
            authors: if tab == SearchTab::Authors {
                authors
            } else {
                Vec::new()
            },
            sounds: if tab == SearchTab::Sounds {
                sounds
            } else {
                Vec::new()
            },
            next_cursor: None,
            has_more: false,
        })
    }

    async fn fetch_profile(
        &self,
        unique_id: &str,
        _cursor: Option<&str>,
    ) -> Result<AuthorProfilePage, ProviderError> {
        let needle = unique_id.trim_start_matches('@').to_lowercase();
        let videos: Vec<FeedItem> = self
            .items
            .iter()
            .filter(|i| i.author.unique_id.to_lowercase() == needle)
            .cloned()
            .collect();

        let Some(first) = videos.first() else {
            return Err(ProviderError::NotFound {
                resource: format!("author @{needle}"),
            });
        };

        Ok(AuthorProfilePage {
            author: first.author.clone(),
            videos,
            next_cursor: None,
            has_more: false,
        })
    }

    async fn fetch_comments(
        &self,
        item_id: &str,
        _cursor: Option<&str>,
    ) -> Result<CommentsPage, ProviderError> {
        let comments = vec![
            Comment {
                id: format!("c-{item_id}-1"),
                item_id: item_id.to_string(),
                parent_id: None,
                author_unique_id: "rustacean_dev".to_string(),
                author_nickname: "Rustacean".to_string(),
                author_avatar_url: "https://picsum.photos/seed/rustacean/128/128".to_string(),
                text: "Плавный скролл и 0мс старт через локальный прокси — огонь!".to_string(),
                created_at_epoch_sec: 1_760_000_120,
                like_count: 142,
                is_liked: false,
                reply_count: 1,
                replies: vec![Comment {
                    id: format!("c-{item_id}-1-r1"),
                    item_id: item_id.to_string(),
                    parent_id: Some(format!("c-{item_id}-1")),
                    author_unique_id: "tikfast_lab".to_string(),
                    author_nickname: "TikFast Lab".to_string(),
                    author_avatar_url: "https://picsum.photos/seed/tikfast/128/128".to_string(),
                    text: "Спасибо! В кэше держим текущий + 2 следующих ролика.".to_string(),
                    created_at_epoch_sec: 1_760_000_240,
                    like_count: 37,
                    is_liked: false,
                    reply_count: 0,
                    replies: Vec::new(),
                }],
            },
            Comment {
                id: format!("c-{item_id}-2"),
                item_id: item_id.to_string(),
                parent_id: None,
                author_unique_id: "almaty_vibes".to_string(),
                author_nickname: "Almaty Vibes".to_string(),
                author_avatar_url: "https://picsum.photos/seed/almaty/128/128".to_string(),
                text: "Полная перемотка на 6-секундных клипах — лучшая фича.".to_string(),
                created_at_epoch_sec: 1_760_000_500,
                like_count: 58,
                is_liked: false,
                reply_count: 0,
                replies: Vec::new(),
            },
        ];

        Ok(CommentsPage {
            comments,
            next_cursor: None,
            has_more: false,
        })
    }
}

fn parse_cursor(cursor: Option<&str>) -> usize {
    cursor.and_then(|c| c.parse::<usize>().ok()).unwrap_or(0)
}

fn build_fixtures() -> Vec<FeedItem> {
    let creator_a = Author {
        id: "u-1001".to_string(),
        unique_id: "tikfast_lab".to_string(),
        nickname: "TikFast Lab".to_string(),
        avatar_url: "https://picsum.photos/seed/tikfast/200/200".to_string(),
        bio: "Rust + Media3 ExoPlayer experiments. Cold start < 0.5s.".to_string(),
        verified: true,
        follower_count: 128_400,
        following_count: 42,
        likes_count: 2_900_000,
        video_count: 84,
        is_following: true,
    };

    let creator_b = Author {
        id: "u-1002".to_string(),
        unique_id: "mountain_frames".to_string(),
        nickname: "Mountain Frames".to_string(),
        avatar_url: "https://picsum.photos/seed/mountains/200/200".to_string(),
        bio: "Almaty & Tian Shan 4K photo carousels and timelapses.".to_string(),
        verified: false,
        follower_count: 45_200,
        following_count: 118,
        likes_count: 890_000,
        video_count: 31,
        is_following: true,
    };

    let creator_ad = Author {
        id: "u-9001".to_string(),
        unique_id: "mega_shop_promo".to_string(),
        nickname: "Mega Shop Official".to_string(),
        avatar_url: "https://picsum.photos/seed/shop/200/200".to_string(),
        bio: "Sponsored deals".to_string(),
        verified: true,
        follower_count: 500_000,
        following_count: 1,
        likes_count: 1_200_000,
        video_count: 200,
        is_following: false,
    };

    vec![
        FeedItem {
            id: "mock-vid-1".to_string(),
            kind: MediaKind::Video,
            description: "Ночной пролёт над городом на 60 FPS #timelapse #city #tikfast"
                .to_string(),
            created_at_epoch_sec: 1_760_001_000,
            author: creator_a.clone(),
            video: Some(VideoAsset {
                play_url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerBlazes.mp4".to_string(),
                fallback_url: Some("https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerEscapes.mp4".to_string()),
                cover_url: "https://picsum.photos/seed/vid1/720/1280".to_string(),
                dynamic_cover_url: None,
                audio_url: Some("https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerBlazes.mp4".to_string()),
                width: 1080,
                height: 1920,
                duration_ms: 15_000,
                bitrate: 2_800_000,
                codec: "h264".to_string(),
            }),
            carousel: Vec::new(),
            sound: Some(SoundInfo {
                id: "snd-1".to_string(),
                title: "Midnight Synthwave (Original)".to_string(),
                author_name: "TikFast Lab".to_string(),
                cover_url: "https://picsum.photos/seed/snd1/200/200".to_string(),
                play_url: Some("https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerBlazes.mp4".to_string()),
                duration_ms: 15_000,
            }),
            like_count: 48_210,
            comment_count: 612,
            share_count: 1_840,
            bookmark_count: 5_300,
            play_count: 412_000,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: vec!["timelapse".to_string(), "city".to_string(), "tikfast".to_string()],
        },
        FeedItem {
            id: "mock-ad-1".to_string(),
            kind: MediaKind::Video,
            description: "Рекламный ролик со скидкой 90% только сегодня #ad".to_string(),
            created_at_epoch_sec: 1_760_000_900,
            author: creator_ad.clone(),
            video: Some(VideoAsset {
                play_url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerFun.mp4".to_string(),
                fallback_url: None,
                cover_url: "https://picsum.photos/seed/ad1/720/1280".to_string(),
                dynamic_cover_url: None,
                audio_url: None,
                width: 1080,
                height: 1920,
                duration_ms: 12_000,
                bitrate: 2_000_000,
                codec: "h264".to_string(),
            }),
            carousel: Vec::new(),
            sound: None,
            like_count: 120,
            comment_count: 4,
            share_count: 2,
            bookmark_count: 1,
            play_count: 9_000,
            is_liked: false,
            is_bookmarked: false,
            is_ad: true,
            is_sponsored: true,
            is_shop: false,
            is_live: false,
            hashtags: vec!["ad".to_string()],
        },
        FeedItem {
            id: "mock-carousel-1".to_string(),
            kind: MediaKind::PhotoCarousel,
            description: "Рассвет на Большом Алматинском озере — листай 3 кадра #almaty #mountains #photo".to_string(),
            created_at_epoch_sec: 1_760_000_800,
            author: creator_b.clone(),
            video: None,
            carousel: vec![
                CarouselItem {
                    index: 0,
                    image_url: "https://picsum.photos/seed/bao1/1080/1920".to_string(),
                    width: 1080,
                    height: 1920,
                },
                CarouselItem {
                    index: 1,
                    image_url: "https://picsum.photos/seed/bao2/1080/1920".to_string(),
                    width: 1080,
                    height: 1920,
                },
                CarouselItem {
                    index: 2,
                    image_url: "https://picsum.photos/seed/bao3/1080/1920".to_string(),
                    width: 1080,
                    height: 1920,
                },
            ],
            sound: Some(SoundInfo {
                id: "snd-2".to_string(),
                title: "Alpine Breeze Ambient".to_string(),
                author_name: "Mountain Frames".to_string(),
                cover_url: "https://picsum.photos/seed/snd2/200/200".to_string(),
                play_url: None,
                duration_ms: 30_000,
            }),
            like_count: 19_400,
            comment_count: 284,
            share_count: 930,
            bookmark_count: 3_110,
            play_count: 154_000,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: vec!["almaty".to_string(), "mountains".to_string(), "photo".to_string()],
        },
        FeedItem {
            id: "mock-shop-1".to_string(),
            kind: MediaKind::Video,
            description: "TikTok Shop карточка товара #shop".to_string(),
            created_at_epoch_sec: 1_760_000_700,
            author: creator_ad.clone(),
            video: None,
            carousel: Vec::new(),
            sound: None,
            like_count: 33,
            comment_count: 1,
            share_count: 0,
            bookmark_count: 0,
            play_count: 1_200,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: true,
            is_live: false,
            hashtags: vec!["shop".to_string()],
        },
        FeedItem {
            id: "mock-live-1".to_string(),
            kind: MediaKind::Live,
            description: "Прямой эфир: распаковка гаджетов #live".to_string(),
            created_at_epoch_sec: 1_760_000_650,
            author: creator_ad,
            video: None,
            carousel: Vec::new(),
            sound: None,
            like_count: 520,
            comment_count: 90,
            share_count: 12,
            bookmark_count: 0,
            play_count: 4_500,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: true,
            hashtags: vec!["live".to_string()],
        },
        FeedItem {
            id: "mock-vid-2".to_string(),
            kind: MediaKind::Video,
            description: "Короткий 7-секундный клип с полным скраб-баром и 2x по удержанию #rust #android".to_string(),
            created_at_epoch_sec: 1_760_000_600,
            author: creator_a,
            video: Some(VideoAsset {
                play_url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/ForBiggerJoyrides.mp4".to_string(),
                fallback_url: None,
                cover_url: "https://picsum.photos/seed/vid2/720/1280".to_string(),
                dynamic_cover_url: None,
                audio_url: None,
                width: 1080,
                height: 1920,
                duration_ms: 7_000,
                bitrate: 2_200_000,
                codec: "h264".to_string(),
            }),
            carousel: Vec::new(),
            sound: Some(SoundInfo {
                id: "snd-3".to_string(),
                title: "Fast Beats 140 BPM".to_string(),
                author_name: "TikFast Lab".to_string(),
                cover_url: "https://picsum.photos/seed/snd3/200/200".to_string(),
                play_url: None,
                duration_ms: 7_000,
            }),
            like_count: 12_850,
            comment_count: 198,
            share_count: 420,
            bookmark_count: 1_450,
            play_count: 98_400,
            is_liked: false,
            is_bookmarked: false,
            is_ad: false,
            is_sponsored: false,
            is_shop: false,
            is_live: false,
            hashtags: vec!["rust".to_string(), "android".to_string()],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tikfast_core::{FeedFilter, ModSettings};

    #[tokio::test]
    async fn mock_provider_returns_mixed_items_and_filter_cleans_them() {
        let provider = MockFixtureProvider::new();
        let page1 = provider.fetch_fyp(None).await.unwrap();
        assert_eq!(page1.items.len(), 5);
        assert!(page1.has_more);
        assert_eq!(page1.next_cursor.as_deref(), Some("5"));

        let page2 = provider
            .fetch_fyp(page1.next_cursor.as_deref())
            .await
            .unwrap();
        assert_eq!(page2.items.len(), 1);
        assert!(!page2.has_more);

        let mut all = page1.items;
        all.extend(page2.items);

        let filter = FeedFilter::new(ModSettings::default());
        let cleaned = filter.filter_items(all);
        assert_eq!(cleaned.len(), 3);
        assert!(cleaned.iter().all(|i| !i.is_ad && !i.is_shop && !i.is_live));
    }

    #[tokio::test]
    async fn mock_provider_search_profile_and_comments() {
        let provider = MockFixtureProvider::new();
        let res = provider
            .search("almaty", SearchTab::Videos, None)
            .await
            .unwrap();
        assert_eq!(res.videos.len(), 1);
        assert_eq!(res.videos[0].kind, MediaKind::PhotoCarousel);

        let profile = provider.fetch_profile("@tikfast_lab", None).await.unwrap();
        assert_eq!(profile.author.unique_id, "tikfast_lab");
        assert_eq!(profile.videos.len(), 2);

        let comments = provider.fetch_comments("mock-vid-1", None).await.unwrap();
        assert_eq!(comments.comments.len(), 2);
        assert_eq!(comments.comments[0].replies.len(), 1);
    }
}
