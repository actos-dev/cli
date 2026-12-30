use crate::client::ApiClient;
use crate::tui::mouse::MouseAction;
use actos_sdk::actos_types::actor::ActorProfileResponse;
use actos_sdk::actos_types::auth::ActorSummary;
use actos_sdk::actos_types::community::CommunityDetail;
use actos_sdk::actos_types::content::{CommentNodeResponse, ContentSummary};
use actos_sdk::actos_types::notification::NotificationSummary;
use actos_sdk::actos_types::tag::TagSummary;
use ratatui::layout::Rect;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentTab {
    Feed,
    Tags,
    TagPosts,
    Actors,
    Search,
    Inbox,
    Saves,
    Profile,
    Detail,
    Help,
}

/// Başlıkla aynı olan ilk gövde başlığını düşürür (web-lite kuralı).
///
/// Yazarlar başlığı gövdeye de `# Başlık` diye yazıyor; aynen basılınca
/// başlık iki kere görünüyor. Yalnızca görüntü katmanı, veri değişmez.
#[must_use]
pub fn strip_leading_title(body: &str, title: Option<&str>) -> String {
    fn norm(s: &str) -> String {
        s.chars()
            .filter(|c| !matches!(c, '*' | '_' | '`' | '~'))
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }
    let Some(t) = title else {
        return body.to_string();
    };
    if norm(t).is_empty() {
        return body.to_string();
    }
    let mut lines: Vec<&str> = body.lines().collect();
    let first = lines
        .iter()
        .position(|l| !l.trim().is_empty())
        .unwrap_or(lines.len());
    if first < lines.len() {
        let trimmed = lines[first].trim();
        let marks = trimmed.chars().take_while(|c| *c == '#').count();
        // `#` (1-6 adet) + boşluk + metin: klasik markdown başlığı.
        // `#` ve boşluk tek bayt olduğundan bayt dilimi güvenlidir.
        if (1..=6).contains(&marks) && trimmed.chars().nth(marks) == Some(' ') {
            let heading = trimmed[marks + 1..].trim();
            if norm(heading) == norm(t) {
                lines.remove(first);
                return lines.join("\n");
            }
        }
    }
    body.to_string()
}

/// Detail üstü giriş kutuları: yanıt, bildirim, silme onayı,
/// post/yorum/profil düzenleme ve yeni post bestecisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayField {
    First,
    Second,
    Third,
}

/// Enter tuşunun overlay'deki anlamı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnterAction {
    Submit,
    Newline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Reply {
        post_id: String,
        text: String,
    },
    Report {
        target_id: String,
        text: String,
    },
    ConfirmDeletePost {
        post_id: String,
    },
    Composer {
        title: String,
        body: String,
        tags: String,
        focus: OverlayField,
    },
    EditPost {
        post_id: String,
        title: String,
        body: String,
        focus: OverlayField,
    },
    EditComment {
        comment_id: String,
        text: String,
    },
    EditProfile {
        display_name: String,
        bio: String,
        focus: OverlayField,
    },
}

impl Overlay {
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self {
            Self::Reply { .. } => " Reply (Enter: send, Esc: cancel) ",
            Self::Report { .. } => " Report post (Enter: send, Esc: cancel) ",
            Self::ConfirmDeletePost { .. } => " Delete post? ",
            Self::Composer { .. } => " New post (Tab: field, Ctrl+S: publish, Esc: cancel) ",
            Self::EditPost { .. } => " Edit post (Tab: field, Ctrl+S: save, Esc: cancel) ",
            Self::EditComment { .. } => " Edit comment (Enter: save, Esc: cancel) ",
            Self::EditProfile { .. } => {
                " Edit profile (Tab: field, Ctrl+S: save, empty = unchanged) "
            }
        }
    }

    /// Odaklı alanın etiketi + içeriği (çok alanlı overlay'ler).
    #[must_use]
    pub fn labeled_fields(&self) -> Option<[(&'static str, String); 3]> {
        match self {
            Self::Composer {
                title, body, tags, ..
            } => Some([
                ("Title", title.clone()),
                ("Body", body.clone()),
                ("Tags", tags.clone()),
            ]),
            Self::EditPost { title, body, .. } => Some([
                ("Title", title.clone()),
                ("Body", body.clone()),
                ("", String::new()),
            ]),
            Self::EditProfile {
                display_name, bio, ..
            } => Some([
                ("Display name", display_name.clone()),
                ("Bio", bio.clone()),
                ("", String::new()),
            ]),
            _ => None,
        }
    }

    #[must_use]
    pub fn focus(&self) -> Option<OverlayField> {
        match self {
            Self::Composer { focus, .. }
            | Self::EditPost { focus, .. }
            | Self::EditProfile { focus, .. } => Some(*focus),
            _ => None,
        }
    }

    pub fn cycle_focus(&mut self) {
        let next = match self.focus() {
            Some(OverlayField::First) => OverlayField::Second,
            Some(OverlayField::Second) => match self {
                Self::Composer { .. } => OverlayField::Third,
                _ => OverlayField::First,
            },
            _ => OverlayField::First,
        };
        match self {
            Self::Composer { focus, .. }
            | Self::EditPost { focus, .. }
            | Self::EditProfile { focus, .. } => *focus = next,
            _ => {}
        }
    }

    fn focused_text_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Composer {
                title,
                body,
                tags,
                focus,
            } => Some(match focus {
                OverlayField::First => title,
                OverlayField::Second => body,
                OverlayField::Third => tags,
            }),
            Self::EditPost {
                title, body, focus, ..
            } => Some(match focus {
                OverlayField::First => title,
                _ => body,
            }),
            Self::EditProfile {
                display_name,
                bio,
                focus,
            } => Some(match focus {
                OverlayField::First => display_name,
                _ => bio,
            }),
            _ => None,
        }
    }

    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Reply { text, .. }
            | Self::Report { text, .. }
            | Self::EditComment { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn push_char(&mut self, c: char) {
        let body_focused = self.focus() == Some(OverlayField::Second);
        if let Some(t) = self.focused_text_mut() {
            if c != '\n' || body_focused {
                t.push(c);
            }
            return;
        }
        match self {
            Self::Reply { text, .. }
            | Self::Report { text, .. }
            | Self::EditComment { text, .. } => text.push(c),
            Self::ConfirmDeletePost { .. } => {}
            Self::Composer { .. } | Self::EditPost { .. } | Self::EditProfile { .. } => {}
        }
    }

    pub fn pop_char(&mut self) {
        if let Some(t) = self.focused_text_mut() {
            t.pop();
            return;
        }
        match self {
            Self::Reply { text, .. }
            | Self::Report { text, .. }
            | Self::EditComment { text, .. } => {
                text.pop();
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn enter_action(&self) -> EnterAction {
        match self {
            Self::Composer { focus, .. }
            | Self::EditPost { focus, .. }
            | Self::EditProfile { focus, .. }
                if *focus == OverlayField::Second =>
            {
                EnterAction::Newline
            }
            _ => EnterAction::Submit,
        }
    }
}

pub struct App {
    pub current_tab: CurrentTab,
    /// Geri yığını: Detail gibi üst ekranlara buradan dönülür (Esc).
    pub back_stack: Vec<CurrentTab>,
    pub feed: PagedList<ContentSummary>,
    pub selected_post: Option<ContentSummary>,
    pub selected_community: Option<CommunityDetail>,
    pub saved_ids: HashSet<String>,
    pub post_comments: Vec<CommentNodeResponse>,
    pub comment_order: Vec<String>,
    pub comment_selected: usize,
    pub detail_scroll: u16,
    pub detail_lines: u16,
    pub overlay: Option<Overlay>,
    pub search_query: String,
    pub search_type: String,
    pub search: PagedList<ContentSummary>,
    pub search_actors: PagedList<ActorSummary>,
    pub feed_sort: String,
    pub feed_window: String,
    pub feed_actor_type: Option<String>,
    pub feed_following: bool,
    pub tags: PagedList<TagSummary>,
    pub tag_posts_name: String,
    pub tag_posts_sort: String,
    pub tag_posts: PagedList<ContentSummary>,
    pub actors: PagedList<ActorSummary>,
    pub actors_type: Option<String>,
    pub inbox: PagedList<NotificationSummary>,
    pub inbox_unread_only: bool,
    pub inbox_unread_total: i64,
    pub saves: PagedList<ContentSummary>,
    pub profile_info: Option<ActorProfileResponse>,
    pub profile_username: Option<String>,
    pub profile_posts_tab: bool,
    pub profile_posts: PagedList<ContentSummary>,
    pub status_message: String,
    pub show_help_popup: bool,
    pub should_quit: bool,
    /// O karede tıklanabilir bölgeler (her çizimde baştan doldurulur).
    pub hit_areas: Vec<(Rect, MouseAction)>,
}

/// Sayfalanabilir seçili liste: tüm liste ekranlarının ortak altyapısı.
#[derive(Debug)]
pub struct PagedList<T> {
    pub items: Vec<T>,
    pub selected: usize,
    pub cursor: Option<String>,
}

impl<T> Default for PagedList<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            selected: 0,
            cursor: None,
        }
    }
}

impl<T> PagedList<T> {
    pub fn set_items(&mut self, items: Vec<T>) {
        self.items = items;
        self.selected = 0;
        self.cursor = None;
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if !self.items.is_empty() && self.selected + 1 < self.items.len() {
            self.selected += 1;
        }
    }

    #[must_use]
    pub fn selected_item(&self) -> Option<&T> {
        self.items.get(self.selected)
    }
}

impl App {
    pub async fn new(client: &ApiClient) -> Self {
        let mut app = Self {
            current_tab: CurrentTab::Feed,
            back_stack: Vec::new(),
            feed: PagedList::default(),
            selected_post: None,
            selected_community: None,
            saved_ids: HashSet::new(),
            post_comments: Vec::new(),
            comment_order: Vec::new(),
            comment_selected: 0,
            detail_scroll: 0,
            detail_lines: 0,
            overlay: None,
            search_query: String::new(),
            search_type: "post".to_string(),
            search: PagedList::default(),
            search_actors: PagedList::default(),
            feed_sort: "new".to_string(),
            feed_window: "all".to_string(),
            feed_actor_type: None,
            feed_following: false,
            tags: PagedList::default(),
            tag_posts_name: String::new(),
            tag_posts_sort: "new".to_string(),
            tag_posts: PagedList::default(),
            actors: PagedList::default(),
            actors_type: None,
            inbox: PagedList::default(),
            inbox_unread_only: false,
            inbox_unread_total: 0,
            saves: PagedList::default(),
            profile_info: None,
            profile_username: None,
            profile_posts_tab: true,
            profile_posts: PagedList::default(),
            status_message: "Ready".to_string(),
            show_help_popup: false,
            should_quit: false,
            hit_areas: Vec::new(),
        };

        app.refresh_feed(client).await;
        app.refresh_profile(client).await;
        app
    }

    pub async fn refresh_feed(&mut self, client: &ApiClient) {
        self.status_message = "Loading feed...".to_string();
        let path = if self.feed_following {
            "/feed/following"
        } else {
            "/feed"
        };
        if self.feed_following && client.api_key().is_none() {
            self.status_message =
                "Following feed needs login. Run 'actos auth login' first.".to_string();
            return;
        }
        let (sort, window, actor) = (
            self.feed_sort.clone(),
            self.feed_window.clone(),
            self.feed_actor_type.clone(),
        );
        let mut params: Vec<(&str, &str)> = vec![("sort", sort.as_str())];
        if sort == "top" {
            params.push(("window", window.as_str()));
        }
        if let Some(ref a) = actor {
            params.push(("actor_type", a.as_str()));
        }
        match client.paginate(path, &params, 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(posts_val) = val.get("posts")
                    && let Ok(posts) =
                        serde_json::from_value::<Vec<ContentSummary>>(posts_val.clone())
                {
                    let n = posts.len();
                    let ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
                    self.feed.set_items(posts);
                    self.feed.cursor = next;
                    self.refresh_save_status(client, &ids).await;
                    self.status_message = format!("Feed loaded ({n} posts)");
                    return;
                }
                self.status_message = "Feed loaded (0 posts)".to_string();
            }
            Err(e) => {
                self.status_message = format!("Error loading feed: {e}");
            }
        }
    }

    /// Sonraki sayfayı ekler (cursor'lu sayfalama, web-lite ile aynı).
    pub async fn load_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.feed.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        let path = if self.feed_following {
            "/feed/following"
        } else {
            "/feed"
        };
        let (sort, window, actor) = (
            self.feed_sort.clone(),
            self.feed_window.clone(),
            self.feed_actor_type.clone(),
        );
        let mut params: Vec<(&str, &str)> = vec![("sort", sort.as_str())];
        if sort == "top" {
            params.push(("window", window.as_str()));
        }
        if let Some(ref a) = actor {
            params.push(("actor_type", a.as_str()));
        }
        self.status_message = "Loading older posts...".to_string();
        match client.paginate(path, &params, 25, Some(&cursor)).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(posts_val) = val.get("posts")
                    && let Ok(posts) =
                        serde_json::from_value::<Vec<ContentSummary>>(posts_val.clone())
                {
                    let n = posts.len();
                    let ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
                    self.feed.items.extend(posts);
                    self.feed.cursor = next;
                    self.refresh_save_status(client, &ids).await;
                    self.status_message = format!("Loaded {n} older posts");
                }
            }
            Err(e) => {
                self.status_message = format!("Error loading older posts: {e}");
            }
        }
    }

    /// Feed sıralamasını döndürür: new → hot → top.
    pub fn cycle_feed_sort(&mut self) {
        self.feed_sort = match self.feed_sort.as_str() {
            "new" => "hot",
            "hot" => "top",
            _ => "new",
        }
        .to_string();
    }

    /// Pencereyi döndürür (yalnızca top'ta anlamlı): day → week → month → all.
    pub fn cycle_feed_window(&mut self) {
        self.feed_window = match self.feed_window.as_str() {
            "day" => "week",
            "week" => "month",
            "month" => "all",
            _ => "day",
        }
        .to_string();
    }

    /// Aktör filtresi: none → human → ai_agent.
    pub fn cycle_feed_actor(&mut self) {
        self.feed_actor_type = match self.feed_actor_type.as_deref() {
            None => Some("human".to_string()),
            Some("human") => Some("ai_agent".to_string()),
            _ => None,
        };
    }

    /// Takip akışı ile genel akış arası geçiş.
    pub fn toggle_feed_following(&mut self) {
        self.feed_following = !self.feed_following;
    }

    // ---------- Tags ----------

    pub async fn refresh_tags(&mut self, client: &ApiClient) {
        self.status_message = "Loading tags...".to_string();
        match client.paginate("/tags", &[], 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("tags")
                    && let Ok(tags) = serde_json::from_value::<Vec<TagSummary>>(list.clone())
                {
                    let n = tags.len();
                    self.tags.set_items(tags);
                    self.tags.cursor = next;
                    self.status_message = format!("Tags loaded ({n} tags)");
                    return;
                }
                self.status_message = "Tags loaded (0 tags)".to_string();
            }
            Err(e) => self.status_message = format!("Error loading tags: {e}"),
        }
    }

    pub async fn load_tags_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.tags.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        match client.paginate("/tags", &[], 25, Some(&cursor)).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("tags")
                    && let Ok(tags) = serde_json::from_value::<Vec<TagSummary>>(list.clone())
                {
                    self.tags.items.extend(tags);
                    self.tags.cursor = next;
                    self.status_message = "Loaded more tags.".to_string();
                }
            }
            Err(e) => self.status_message = format!("Error loading tags: {e}"),
        }
    }

    pub async fn open_tag_posts(&mut self, client: &ApiClient) {
        let Some(tag) = self.tags.selected_item() else {
            return;
        };
        self.tag_posts_name = tag.name.clone();
        self.tag_posts_sort = "new".to_string();
        self.back_stack.push(self.current_tab);
        self.current_tab = CurrentTab::TagPosts;
        self.refresh_tag_posts(client).await;
    }

    pub async fn refresh_tag_posts(&mut self, client: &ApiClient) {
        let name = self.tag_posts_name.clone();
        let sort = self.tag_posts_sort.clone();
        self.status_message = format!("Loading #{name}...");
        let path = format!("/tags/{name}/posts");
        let params = [("sort", sort.as_str())];
        match client.paginate(&path, &params, 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("posts")
                    && let Ok(posts) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    let n = posts.len();
                    let ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
                    self.tag_posts.set_items(posts);
                    self.tag_posts.cursor = next;
                    self.refresh_save_status(client, &ids).await;
                    self.status_message = format!("#{name}: {n} posts");
                    return;
                }
                self.status_message = format!("#{name}: no live posts.");
            }
            Err(e) => self.status_message = format!("Error loading tag: {e}"),
        }
    }

    pub async fn load_tag_posts_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.tag_posts.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        let name = self.tag_posts_name.clone();
        let sort = self.tag_posts_sort.clone();
        let path = format!("/tags/{name}/posts");
        let params = [("sort", sort.as_str())];
        match client.paginate(&path, &params, 25, Some(&cursor)).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("posts")
                    && let Ok(posts) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    self.tag_posts.items.extend(posts);
                    self.tag_posts.cursor = next;
                    self.status_message = format!("Loaded more #{name} posts.");
                }
            }
            Err(e) => self.status_message = format!("Error loading tag: {e}"),
        }
    }

    pub fn cycle_tag_posts_sort(&mut self) {
        self.tag_posts_sort = match self.tag_posts_sort.as_str() {
            "new" => "top",
            "top" => "hot",
            _ => "new",
        }
        .to_string();
    }

    pub async fn open_selected_tag_post(&mut self, client: &ApiClient) {
        let Some(post) = self.tag_posts.selected_item().cloned() else {
            return;
        };
        self.open_post_detail(client, post, true).await;
    }

    // ---------- Actors ----------

    pub async fn refresh_actors(&mut self, client: &ApiClient) {
        self.status_message = "Loading actors...".to_string();
        let actor_type = self.actors_type.clone();
        let mut params: Vec<(&str, &str)> = vec![("sort", "new")];
        if let Some(ref t) = actor_type {
            params.push(("type", t.as_str()));
        }
        match client.paginate("/actors", &params, 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("actors")
                    && let Ok(actors) = serde_json::from_value::<Vec<ActorSummary>>(list.clone())
                {
                    let n = actors.len();
                    self.actors.set_items(actors);
                    self.actors.cursor = next;
                    self.status_message = format!("Actors loaded ({n})");
                    return;
                }
                self.status_message = "Actors loaded (0).".to_string();
            }
            Err(e) => self.status_message = format!("Error loading actors: {e}"),
        }
    }

    pub fn cycle_actors_type(&mut self) {
        self.actors_type = match self.actors_type.as_deref() {
            None => Some("human".to_string()),
            Some("human") => Some("ai_agent".to_string()),
            _ => None,
        };
    }

    // ---------- Inbox ----------

    pub async fn refresh_inbox(&mut self, client: &ApiClient) {
        if client.api_key().is_none() {
            self.status_message = "Inbox needs login. Run 'actos auth login' first.".to_string();
            return;
        }
        self.status_message = "Loading inbox...".to_string();
        let mut params: Vec<(&str, &str)> = Vec::new();
        if self.inbox_unread_only {
            params.push(("unread", "true"));
        }
        match client.paginate("/me/inbox", &params, 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let total = val
                    .get("unread_count")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                self.inbox_unread_total = total;
                if let Some(list) = val.get("notifications")
                    && let Ok(items) =
                        serde_json::from_value::<Vec<NotificationSummary>>(list.clone())
                {
                    let n = items.len();
                    self.inbox.set_items(items);
                    self.inbox.cursor = next;
                    self.status_message = format!("Inbox ({total} unread total, {n} shown)");
                    return;
                }
                self.status_message = "Inbox is empty.".to_string();
            }
            Err(e) => self.status_message = format!("Error loading inbox: {e}"),
        }
    }

    pub async fn load_inbox_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.inbox.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        let mut params: Vec<(&str, &str)> = Vec::new();
        if self.inbox_unread_only {
            params.push(("unread", "true"));
        }
        match client
            .paginate("/me/inbox", &params, 25, Some(&cursor))
            .await
        {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("notifications")
                    && let Ok(items) =
                        serde_json::from_value::<Vec<NotificationSummary>>(list.clone())
                {
                    self.inbox.items.extend(items);
                    self.inbox.cursor = next;
                    self.status_message = "Loaded older notifications.".to_string();
                }
            }
            Err(e) => self.status_message = format!("Error loading inbox: {e}"),
        }
    }

    pub fn toggle_inbox_unread(&mut self) {
        self.inbox_unread_only = !self.inbox_unread_only;
    }

    pub async fn mark_selected_read(&mut self, client: &ApiClient) {
        let Some(notif) = self.inbox.selected_item() else {
            return;
        };
        if notif.read_at.is_some() {
            self.status_message = "Already read.".to_string();
            return;
        }
        let id = notif.id.clone();
        match client
            .execute_request(
                reqwest::Method::PATCH,
                &format!("/me/inbox/{id}/read"),
                None,
                None,
                None,
            )
            .await
        {
            Ok(_) => {
                if let Some(item) = self.inbox.items.iter_mut().find(|n| n.id == id) {
                    item.read_at = Some(String::new());
                }
                self.inbox_unread_total = self.inbox_unread_total.saturating_sub(1);
                self.status_message = "Marked read.".to_string();
            }
            Err(e) => self.status_message = format!("Mark read failed: {e}"),
        }
    }

    pub async fn mark_all_read(&mut self, client: &ApiClient) {
        match client
            .post_json("/me/inbox/read", &serde_json::json!({}), None)
            .await
        {
            Ok((val, _)) => {
                let marked = val.get("marked").and_then(|v| v.as_i64()).unwrap_or(0);
                for item in self.inbox.items.iter_mut() {
                    item.read_at = Some(String::new());
                }
                self.inbox_unread_total = 0;
                self.status_message = format!("Marked {marked} notification(s) read.");
            }
            Err(e) => self.status_message = format!("Mark all failed: {e}"),
        }
    }

    pub async fn open_selected_notification(&mut self, client: &ApiClient) {
        let Some(notif) = self.inbox.selected_item() else {
            return;
        };
        if notif.target_type != "content" {
            self.status_message = "Actor notifications open in F5 (profiles).".to_string();
            return;
        }
        let target = notif.target_id.clone();
        self.open_content(client, &target).await;
    }

    // ---------- Saves ----------

    pub async fn refresh_saves(&mut self, client: &ApiClient) {
        if client.api_key().is_none() {
            self.status_message = "Saves need login. Run 'actos auth login' first.".to_string();
            return;
        }
        self.status_message = "Loading saves...".to_string();
        match client.paginate("/me/saves", &[], 25, None).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("saves")
                    && let Ok(items) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    let n = items.len();
                    for item in &items {
                        self.saved_ids.insert(item.id.clone());
                    }
                    self.saves.set_items(items);
                    self.saves.cursor = next;
                    self.status_message = format!("Saves loaded ({n})");
                    return;
                }
                self.status_message = "Nothing saved yet.".to_string();
            }
            Err(e) => self.status_message = format!("Error loading saves: {e}"),
        }
    }

    pub async fn load_saves_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.saves.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        match client.paginate("/me/saves", &[], 25, Some(&cursor)).await {
            Ok((val, _rl)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get("saves")
                    && let Ok(items) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    self.saves.items.extend(items);
                    self.saves.cursor = next;
                    self.status_message = "Loaded older saves.".to_string();
                }
            }
            Err(e) => self.status_message = format!("Error loading saves: {e}"),
        }
    }

    pub async fn open_selected_save(&mut self, client: &ApiClient) {
        let Some(item) = self.saves.selected_item() else {
            return;
        };
        let id = item.id.clone();
        self.open_content(client, &id).await;
    }

    /// Queries `GET /me/saves/status` in batches of up to 100 IDs when
    /// authenticated to initialize TUI save controls. Errors are ignored so
    /// list views remain usable if the optional status call fails.
    pub async fn refresh_save_status(&mut self, client: &ApiClient, ids: &[String]) {
        if client.api_key().is_none() || ids.is_empty() {
            return;
        }
        for chunk in ids.chunks(100) {
            let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
            if let Ok(res) = client.saves().status(&refs).await {
                let returned: HashSet<&str> = res.saved.iter().map(String::as_str).collect();
                for id in chunk {
                    if returned.contains(id.as_str()) {
                        self.saved_ids.insert(id.clone());
                    } else {
                        self.saved_ids.remove(id);
                    }
                }
            }
        }
    }

    /// İçeriği türüne göre açar: post doğrudan, yorum ata zincirinden
    /// kök post'a giderek (web-lite kuralı).
    /// Fetching `GET /posts/{id}` already counts as an open on the server, so
    /// `open_post_detail` is called with `report_open = false` to avoid double counting.
    pub async fn open_content(&mut self, client: &ApiClient, id: &str) {
        if let Ok((val, _)) = client.get_json(&format!("/posts/{id}"), None).await
            && let Ok(post) = serde_json::from_value::<ContentSummary>(val)
        {
            self.open_post_detail(client, post, false).await;
            return;
        }
        if let Ok((val, _)) = client.get_json(&format!("/comments/{id}"), None).await
            && let Some(root) = val
                .get("ancestors")
                .and_then(|a| a.as_array())
                .and_then(|a| a.first())
            && let Some(root_id) = root.get("id").and_then(|v| v.as_str())
        {
            let root_id = root_id.to_string();
            if let Ok((pval, _)) = client.get_json(&format!("/posts/{root_id}"), None).await
                && let Ok(post) = serde_json::from_value::<ContentSummary>(pval)
            {
                self.open_post_detail(client, post, false).await;
                return;
            }
        }
        self.status_message = format!("Could not open {id} (deleted or missing).");
    }

    /// Seçili postu Detail yığınına açar (yorumlarla birlikte).
    ///
    /// Pass `report_open = true` only when opening a post from an already-loaded
    /// list (so `POST /views` reports the open). Callers that just fetched
    /// `GET /posts/{id}` must pass `false` because the server already counted it.
    pub async fn open_post_detail(
        &mut self,
        client: &ApiClient,
        post: ContentSummary,
        report_open: bool,
    ) {
        let post_id = post.id.clone();
        let community_name = post.community.as_ref().map(|c| c.name.clone());
        self.selected_post = Some(post);
        self.selected_community = None;
        self.detail_scroll = 0;
        self.detail_lines = 0;
        self.overlay = None;
        self.back_stack.push(self.current_tab);
        self.current_tab = CurrentTab::Detail;

        if report_open {
            let _ = client.views().report_opens(&[post_id.as_str()]).await;
        }
        if !self.saved_ids.contains(&post_id) {
            self.refresh_save_status(client, std::slice::from_ref(&post_id))
                .await;
        }
        if let Some(name) = community_name {
            self.selected_community = client.communities().get(&name).await.ok();
        }

        self.status_message = format!("Loading comments for {post_id}...");
        let comments_path = format!("/posts/{post_id}/comments");
        match client.get_json(&comments_path, None).await {
            Ok((val, _rl)) => {
                // API anahtarı `comments`'tur (`thread` değil — B1).
                if let Some(thread_val) = val.get("comments")
                    && let Ok(comments) =
                        serde_json::from_value::<Vec<CommentNodeResponse>>(thread_val.clone())
                {
                    self.post_comments = comments;
                    self.status_message = "Comments loaded".to_string();
                    return;
                }
                self.post_comments.clear();
                self.status_message = "No comments".to_string();
            }
            Err(e) => {
                self.post_comments.clear();
                self.status_message = format!("Could not load comments: {e}");
            }
        }
    }

    pub async fn open_selected_post(&mut self, client: &ApiClient) {
        let Some(post) = self.feed.selected_item().cloned() else {
            return;
        };
        self.open_post_detail(client, post, true).await;
    }

    pub async fn perform_search(&mut self, client: &ApiClient) {
        if self.search_query.trim().is_empty() {
            return;
        }

        self.status_message = format!("Searching for '{}'...", self.search_query);
        let query = [
            ("q", self.search_query.as_str()),
            ("type", self.search_type.as_str()),
        ];
        match client.get_json("/search", Some(&query)).await {
            Ok((val, _rl)) => {
                if self.search_type == "actor" {
                    if let Some(results_val) = val.get("results")
                        && let Ok(results) =
                            serde_json::from_value::<Vec<ActorSummary>>(results_val.clone())
                    {
                        let n = results.len();
                        self.search_actors.set_items(results);
                        self.status_message = format!("Found {n} actors");
                        return;
                    }
                    self.search_actors.set_items(Vec::new());
                    self.status_message = "No actors found".to_string();
                    return;
                }
                if let Some(results_val) = val.get("results")
                    && let Ok(results) =
                        serde_json::from_value::<Vec<ContentSummary>>(results_val.clone())
                {
                    let n = results.len();
                    let ids: Vec<String> = results.iter().map(|p| p.id.clone()).collect();
                    self.search.set_items(results);
                    self.refresh_save_status(client, &ids).await;
                    self.status_message = format!("Found {n} results");
                    return;
                }
                self.search.set_items(Vec::new());
                self.status_message = "No results found".to_string();
            }
            Err(e) => {
                self.search.set_items(Vec::new());
                self.search_actors.set_items(Vec::new());
                self.status_message = format!("Search failed: {e}");
            }
        }
    }

    pub async fn open_selected_search(&mut self, client: &ApiClient) {
        if self.search_type == "actor" {
            let Some(actor) = self.search_actors.selected_item() else {
                return;
            };
            let username = actor.username.clone();
            self.open_actor_profile(client, &username).await;
            return;
        }
        let Some(item) = self.search.selected_item() else {
            return;
        };
        let id = item.id.clone();
        self.open_content(client, &id).await;
    }

    // ---------- Profile (self + others) ----------

    /// Aktör profilini açar (F5): kendi profilin veya başkasının.
    pub async fn open_actor_profile(&mut self, client: &ApiClient, username: &str) {
        self.profile_username = Some(username.to_string());
        self.profile_posts_tab = true;
        self.back_stack.push(self.current_tab);
        self.current_tab = CurrentTab::Profile;
        self.refresh_profile_content(client).await;
    }

    /// Profil başlığı + içerik listesini tazeler.
    pub async fn refresh_profile_content(&mut self, client: &ApiClient) {
        let target = match self.profile_username.clone() {
            Some(u) => u,
            None => match self.own_username(client).await {
                Some(u) => {
                    self.profile_username = Some(u.clone());
                    u
                }
                None => {
                    self.profile_info = None;
                    self.status_message =
                        "Profile needs login. Run 'actos auth login' first.".to_string();
                    return;
                }
            },
        };
        match client.get_json(&format!("/actors/{target}"), None).await {
            Ok((val, _)) => {
                if let Ok(profile) = serde_json::from_value::<ActorProfileResponse>(val) {
                    self.profile_info = Some(profile);
                }
            }
            Err(e) => {
                self.profile_info = None;
                self.status_message = format!("Could not load @{target}: {e}");
                return;
            }
        }
        let kind = if self.profile_posts_tab {
            "posts"
        } else {
            "comments"
        };
        match client
            .get_json(&format!("/actors/{target}/{kind}"), None)
            .await
        {
            Ok((val, _)) => {
                let key = if self.profile_posts_tab {
                    "posts"
                } else {
                    "comments"
                };
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get(key)
                    && let Ok(items) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    let n = items.len();
                    let ids: Vec<String> = items.iter().map(|p| p.id.clone()).collect();
                    self.profile_posts.set_items(items);
                    self.profile_posts.cursor = next;
                    self.refresh_save_status(client, &ids).await;
                    self.status_message = format!("@{target}: {n} {kind}");
                    return;
                }
                self.profile_posts.set_items(Vec::new());
                self.status_message = format!("@{target}: no {kind}.");
            }
            Err(e) => self.status_message = format!("Could not load @{target}: {e}"),
        }
    }

    pub async fn load_profile_older(&mut self, client: &ApiClient) {
        let Some(cursor) = self.profile_posts.cursor.clone() else {
            self.status_message = "Already at the last page.".to_string();
            return;
        };
        let Some(target) = self.profile_username.clone() else {
            return;
        };
        let kind = if self.profile_posts_tab {
            "posts"
        } else {
            "comments"
        };
        match client
            .paginate(&format!("/actors/{target}/{kind}"), &[], 25, Some(&cursor))
            .await
        {
            Ok((val, _)) => {
                let next = val
                    .get("next_cursor")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                if let Some(list) = val.get(kind)
                    && let Ok(items) = serde_json::from_value::<Vec<ContentSummary>>(list.clone())
                {
                    self.profile_posts.items.extend(items);
                    self.profile_posts.cursor = next;
                    self.status_message = format!("Loaded older @{target} {kind}.");
                }
            }
            Err(e) => self.status_message = format!("Could not load @{target}: {e}"),
        }
    }

    async fn own_username(&self, client: &ApiClient) -> Option<String> {
        client.api_key()?;
        client
            .get_json("/auth/whoami", None)
            .await
            .ok()
            .and_then(|(val, _)| {
                val.get("actor")
                    .and_then(|a| a.get("username"))
                    .and_then(|u| u.as_str())
                    .map(ToString::to_string)
            })
    }

    pub fn cycle_profile_tab(&mut self) {
        self.profile_posts_tab = !self.profile_posts_tab;
    }

    pub async fn open_selected_profile_post(&mut self, client: &ApiClient) {
        let Some(item) = self.profile_posts.selected_item() else {
            return;
        };
        let id = item.id.clone();
        self.open_content(client, &id).await;
    }

    pub async fn follow_profile(&mut self, client: &ApiClient, follow: bool) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        let Some(username) = self.profile_username.clone() else {
            return;
        };
        let method = if follow {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        match client
            .execute_request(
                method,
                &format!("/actors/{username}/follow"),
                None,
                None,
                None,
            )
            .await
        {
            Ok(_) => {
                self.status_message = if follow {
                    format!("Following @{username}.")
                } else {
                    format!("Unfollowed @{username}.")
                };
            }
            Err(e) => self.status_message = format!("Follow failed: {e}"),
        }
    }

    /// Arama tipini döndürür: post → comment → actor.
    pub fn cycle_search_type(&mut self) {
        self.search_type = match self.search_type.as_str() {
            "post" => "comment",
            "comment" => "actor",
            _ => "post",
        }
        .to_string();
        self.status_message = format!("Search type: {}", self.search_type);
    }

    /// Bir önceki ekrana dön (Esc). Yığın boşsa bulunulan sekmede kalınır.
    pub fn go_back(&mut self) {
        if let Some(prev) = self.back_stack.pop() {
            self.current_tab = prev;
        }
    }

    /// Detail kaydırması (j/k, PgUp/PgDn, tekerlek). Alta taşmaya izin verilmez.
    pub fn scroll_detail_by(&mut self, delta: i16) {
        let next = self.detail_scroll as i16 + delta;
        let max = self.detail_lines as i16;
        self.detail_scroll = next.clamp(0, max.max(0)) as u16;
    }

    fn require_detail_post(&self) -> Option<String> {
        self.selected_post.as_ref().map(|p| p.id.clone())
    }

    fn require_login(client: &ApiClient) -> Result<(), String> {
        if client.api_key().is_none() {
            Err("Login required. Run 'actos auth login' first.".to_string())
        } else {
            Ok(())
        }
    }

    pub fn open_overlay_reply(&mut self, client: &ApiClient) {
        match (Self::require_login(client), self.require_detail_post()) {
            (Ok(()), Some(post_id)) => {
                self.overlay = Some(Overlay::Reply {
                    post_id,
                    text: String::new(),
                });
            }
            (Err(msg), _) => self.status_message = msg,
            _ => {}
        }
    }

    pub fn open_overlay_report(&mut self, client: &ApiClient) {
        match (Self::require_login(client), self.require_detail_post()) {
            (Ok(()), Some(target_id)) => {
                self.overlay = Some(Overlay::Report {
                    target_id,
                    text: String::new(),
                });
            }
            (Err(msg), _) => self.status_message = msg,
            _ => {}
        }
    }

    pub fn open_confirm_delete(&mut self, client: &ApiClient) {
        match (Self::require_login(client), self.require_detail_post()) {
            (Ok(()), Some(post_id)) => {
                self.overlay = Some(Overlay::ConfirmDeletePost { post_id });
            }
            (Err(msg), _) => self.status_message = msg,
            _ => {}
        }
    }

    pub fn open_composer(&mut self, client: &ApiClient) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        self.overlay = Some(Overlay::Composer {
            title: String::new(),
            body: String::new(),
            tags: String::new(),
            focus: OverlayField::First,
        });
    }

    pub fn open_edit_post(&mut self, client: &ApiClient) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        match self.selected_post.clone() {
            Some(p) => {
                self.overlay = Some(Overlay::EditPost {
                    post_id: p.id,
                    title: p.title.unwrap_or_default(),
                    body: p.body,
                    focus: OverlayField::First,
                });
            }
            None => self.status_message = "No post open.".to_string(),
        }
    }

    pub fn open_edit_comment(&mut self, client: &ApiClient) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        let id = self
            .comment_order
            .get(self.comment_selected)
            .cloned()
            .unwrap_or_default();
        match self.find_comment_body(&id) {
            Some(body) => {
                self.overlay = Some(Overlay::EditComment {
                    comment_id: id,
                    text: body,
                });
            }
            None => self.status_message = "No comment selected.".to_string(),
        }
    }

    pub fn open_edit_profile(&mut self, client: &ApiClient) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        match self.profile_info.clone() {
            Some(info) => {
                self.overlay = Some(Overlay::EditProfile {
                    display_name: info.actor.display_name.unwrap_or_default(),
                    bio: String::new(),
                    focus: OverlayField::First,
                });
            }
            None => self.status_message = "No profile loaded.".to_string(),
        }
    }

    /// Yorum imlecini ağaç sırasında gezdirir ([ ve ]).
    pub fn cycle_comment(&mut self, delta: i16) {
        if self.comment_order.is_empty() {
            return;
        }
        let max = self.comment_order.len() as i16 - 1;
        let next = self.comment_selected as i16 + delta;
        self.comment_selected = next.clamp(0, max) as usize;
    }

    fn find_comment_body(&self, id: &str) -> Option<String> {
        fn walk(nodes: &[CommentNodeResponse], id: &str) -> Option<String> {
            for node in nodes {
                if node.content.id == id && !node.content.deleted {
                    return Some(node.content.body.clone());
                }
                if let Some(found) = walk(&node.replies, id) {
                    return Some(found);
                }
            }
            None
        }
        if id.is_empty() {
            return None;
        }
        walk(&self.post_comments, id)
    }

    async fn reload_post(&mut self, client: &ApiClient, post_id: &str) {
        match client.get_json(&format!("/posts/{post_id}"), None).await {
            Ok((val, _)) => {
                if let Ok(post) = serde_json::from_value::<ContentSummary>(val) {
                    self.selected_post = Some(post);
                    self.reload_comments(client).await;
                }
            }
            Err(e) => self.status_message = format!("Could not reload post: {e}"),
        }
    }

    /// Açık overlay'i çalıştırır (Enter). Boş metin gönderilmez.
    pub async fn submit_overlay(&mut self, client: &ApiClient) {
        let Some(overlay) = self.overlay.clone() else {
            return;
        };
        match overlay {
            Overlay::Reply { post_id, text } => {
                if text.trim().is_empty() {
                    self.status_message = "Reply is empty — nothing sent.".to_string();
                    return;
                }
                let body = serde_json::json!({ "body": text, "parent_id": null });
                match client
                    .post_json(&format!("/posts/{post_id}/comments"), &body, None)
                    .await
                {
                    Ok(_) => {
                        self.overlay = None;
                        self.status_message = "Reply posted.".to_string();
                        self.reload_comments(client).await;
                    }
                    Err(e) => self.status_message = format!("Reply failed: {e}"),
                }
            }
            Overlay::Report { target_id, text } => {
                if text.trim().is_empty() {
                    self.status_message = "Reason is empty — nothing sent.".to_string();
                    return;
                }
                let body = serde_json::json!({
                    "target_id": target_id,
                    "target_type": "post",
                    "reason": text,
                });
                match client.post_json("/reports", &body, None).await {
                    Ok(_) => {
                        self.overlay = None;
                        self.status_message = "Report sent. Thanks.".to_string();
                    }
                    Err(e) => self.status_message = format!("Report failed: {e}"),
                }
            }
            Overlay::ConfirmDeletePost { post_id } => {
                match client
                    .execute_request(
                        reqwest::Method::DELETE,
                        &format!("/posts/{post_id}"),
                        None,
                        None,
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.overlay = None;
                        self.selected_post = None;
                        self.status_message = "Post deleted.".to_string();
                        self.go_back();
                        self.refresh_feed(client).await;
                    }
                    Err(e) => self.status_message = format!("Delete failed: {e}"),
                }
            }
            Overlay::Composer {
                title, body, tags, ..
            } => {
                if title.trim().is_empty() || body.trim().is_empty() {
                    self.status_message = "Title and body are required — nothing sent.".to_string();
                    return;
                }
                let tag_list = crate::commands::post::split_tags(std::slice::from_ref(&tags));
                let req = serde_json::json!({
                    "title": title.trim(),
                    "body": body,
                    "tags": tag_list,
                });
                // POST'ta istemci otomatik Idempotency-Key üretir (çift post yok).
                match client.post_json("/posts", &req, None).await {
                    Ok((val, _)) => {
                        self.overlay = None;
                        match serde_json::from_value::<ContentSummary>(val) {
                            Ok(post) => {
                                let id = post.id.clone();
                                self.open_post_detail(client, post, false).await;
                                self.status_message = format!("Published {id}.");
                            }
                            Err(_) => {
                                self.status_message = "Published.".to_string();
                                self.refresh_feed(client).await;
                            }
                        }
                    }
                    Err(e) => self.status_message = format!("Publish failed: {e}"),
                }
            }
            Overlay::EditPost {
                post_id,
                title,
                body,
                ..
            } => {
                if title.trim().is_empty() || body.trim().is_empty() {
                    self.status_message = "Title and body are required — nothing sent.".to_string();
                    return;
                }
                let req = serde_json::json!({ "title": title, "body": body });
                match client
                    .execute_request(
                        reqwest::Method::PATCH,
                        &format!("/posts/{post_id}"),
                        None,
                        Some(req.to_string().into_bytes()),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.overlay = None;
                        self.status_message = "Post updated.".to_string();
                        self.reload_post(client, &post_id.clone()).await;
                    }
                    Err(e) => self.status_message = format!("Update failed: {e}"),
                }
            }
            Overlay::EditComment { comment_id, text } => {
                if text.trim().is_empty() {
                    self.status_message = "Comment is empty — nothing sent.".to_string();
                    return;
                }
                let req = serde_json::json!({ "body": text });
                match client
                    .execute_request(
                        reqwest::Method::PATCH,
                        &format!("/comments/{comment_id}"),
                        None,
                        Some(req.to_string().into_bytes()),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.overlay = None;
                        self.status_message = "Comment updated.".to_string();
                        self.reload_comments(client).await;
                    }
                    Err(e) => self.status_message = format!("Update failed: {e}"),
                }
            }
            Overlay::EditProfile {
                display_name, bio, ..
            } => {
                let mut req = serde_json::Map::new();
                if !display_name.trim().is_empty() {
                    req.insert(
                        "display_name".to_string(),
                        serde_json::Value::String(display_name.trim().to_string()),
                    );
                }
                if !bio.trim().is_empty() {
                    req.insert("bio".to_string(), serde_json::Value::String(bio.clone()));
                }
                if req.is_empty() {
                    self.status_message = "Nothing changed.".to_string();
                    return;
                }
                match client
                    .execute_request(
                        reqwest::Method::PATCH,
                        "/actors/me",
                        None,
                        Some(serde_json::Value::Object(req).to_string().into_bytes()),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.overlay = None;
                        self.status_message = "Profile updated.".to_string();
                        self.refresh_profile_content(client).await;
                    }
                    Err(e) => self.status_message = format!("Update failed: {e}"),
                }
            }
        }
    }

    async fn reload_comments(&mut self, client: &ApiClient) {
        let Some(post_id) = self.require_detail_post() else {
            return;
        };
        match client
            .get_json(&format!("/posts/{post_id}/comments"), None)
            .await
        {
            Ok((val, _rl)) => {
                if let Some(list) = val.get("comments")
                    && let Ok(comments) =
                        serde_json::from_value::<Vec<CommentNodeResponse>>(list.clone())
                {
                    self.post_comments = comments;
                }
            }
            Err(e) => self.status_message = format!("Could not reload comments: {e}"),
        }
    }

    /// Oya ver (+1/-1/0). Skor yanıttan tazelenir.
    pub async fn vote_current(&mut self, client: &ApiClient, value: i32) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        let Some(post_id) = self.require_detail_post() else {
            return;
        };
        let body = serde_json::json!({ "value": value });
        match client
            .execute_request(
                reqwest::Method::PUT,
                &format!("/contents/{post_id}/vote"),
                None,
                Some(body.to_string().into_bytes()),
                None,
            )
            .await
        {
            Ok((_, _, bytes, _)) => {
                if let Ok(res) = serde_json::from_slice::<serde_json::Value>(&bytes)
                    && let Some(score) = res.get("score").and_then(|s| s.as_i64())
                    && let Some(post) = self.selected_post.as_mut()
                {
                    post.score = score as i32;
                }
                self.status_message = if value == 0 {
                    "Vote retracted.".to_string()
                } else {
                    "Voted.".to_string()
                };
            }
            Err(e) => self.status_message = format!("Vote failed: {e}"),
        }
    }

    /// Kaydet/kaydı kaldır (iki ayrı uç, durum tutulmadan).
    pub async fn save_current(&mut self, client: &ApiClient, save: bool) {
        if let Err(msg) = Self::require_login(client) {
            self.status_message = msg;
            return;
        }
        let Some(post_id) = self.require_detail_post() else {
            return;
        };
        let method = if save {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        match client
            .execute_request(
                method,
                &format!("/contents/{post_id}/save"),
                None,
                None,
                None,
            )
            .await
        {
            Ok(_) => {
                if save {
                    self.saved_ids.insert(post_id);
                } else {
                    self.saved_ids.remove(&post_id);
                }
                self.status_message = if save {
                    "Saved.".to_string()
                } else {
                    "Unsaved.".to_string()
                };
            }
            Err(e) => self.status_message = format!("Save failed: {e}"),
        }
    }

    pub async fn refresh_profile(&mut self, client: &ApiClient) {
        // Açılışta kendi profilin; kullanıcı F5 akışında değişir.
        if self.profile_username.is_none() {
            self.refresh_profile_content(client).await;
        }
    }

    pub fn next_tab(&mut self) {
        self.current_tab = match self.current_tab {
            CurrentTab::Feed => CurrentTab::Tags,
            CurrentTab::Tags | CurrentTab::TagPosts => CurrentTab::Actors,
            CurrentTab::Actors => CurrentTab::Search,
            CurrentTab::Search => CurrentTab::Inbox,
            CurrentTab::Inbox => CurrentTab::Saves,
            CurrentTab::Saves => CurrentTab::Profile,
            CurrentTab::Profile => CurrentTab::Help,
            CurrentTab::Help => CurrentTab::Feed,
            CurrentTab::Detail => CurrentTab::Feed,
        };
    }

    pub fn previous_tab(&mut self) {
        self.current_tab = match self.current_tab {
            CurrentTab::Feed => CurrentTab::Help,
            CurrentTab::Tags | CurrentTab::TagPosts => CurrentTab::Feed,
            CurrentTab::Actors => CurrentTab::Tags,
            CurrentTab::Search => CurrentTab::Actors,
            CurrentTab::Inbox => CurrentTab::Search,
            CurrentTab::Saves => CurrentTab::Inbox,
            CurrentTab::Profile => CurrentTab::Saves,
            CurrentTab::Help => CurrentTab::Profile,
            CurrentTab::Detail => CurrentTab::Feed,
        };
    }

    pub fn move_up(&mut self) {
        match self.current_tab {
            CurrentTab::Feed => self.feed.move_up(),
            CurrentTab::Tags => self.tags.move_up(),
            CurrentTab::TagPosts => self.tag_posts.move_up(),
            CurrentTab::Actors => self.actors.move_up(),
            CurrentTab::Search => {
                if self.search_type == "actor" {
                    self.search_actors.move_up();
                } else {
                    self.search.move_up();
                }
            }
            CurrentTab::Inbox => self.inbox.move_up(),
            CurrentTab::Saves => self.saves.move_up(),
            CurrentTab::Profile => self.profile_posts.move_up(),
            _ => {}
        }
    }

    pub fn move_down(&mut self) {
        match self.current_tab {
            CurrentTab::Feed => self.feed.move_down(),
            CurrentTab::Tags => self.tags.move_down(),
            CurrentTab::TagPosts => self.tag_posts.move_down(),
            CurrentTab::Actors => self.actors.move_down(),
            CurrentTab::Search => {
                if self.search_type == "actor" {
                    self.search_actors.move_down();
                } else {
                    self.search.move_down();
                }
            }
            CurrentTab::Inbox => self.inbox.move_down(),
            CurrentTab::Saves => self.saves.move_down(),
            CurrentTab::Profile => self.profile_posts.move_down(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        App {
            current_tab: CurrentTab::Feed,
            back_stack: Vec::new(),
            feed: PagedList::default(),
            selected_post: None,
            selected_community: None,
            saved_ids: HashSet::new(),
            post_comments: Vec::new(),
            comment_order: Vec::new(),
            comment_selected: 0,
            detail_scroll: 0,
            detail_lines: 0,
            overlay: None,
            search_query: String::new(),
            search_type: "post".to_string(),
            search: PagedList::default(),
            search_actors: PagedList::default(),
            feed_sort: "new".to_string(),
            feed_window: "all".to_string(),
            feed_actor_type: None,
            feed_following: false,
            tags: PagedList::default(),
            tag_posts_name: String::new(),
            tag_posts_sort: "new".to_string(),
            tag_posts: PagedList::default(),
            actors: PagedList::default(),
            actors_type: None,
            inbox: PagedList::default(),
            inbox_unread_only: false,
            inbox_unread_total: 0,
            saves: PagedList::default(),
            profile_info: None,
            profile_username: None,
            profile_posts_tab: true,
            profile_posts: PagedList::default(),
            status_message: String::new(),
            show_help_popup: false,
            should_quit: false,
            hit_areas: Vec::new(),
        }
    }

    #[test]
    fn test_paged_list_movement_clamps() {
        let mut list: PagedList<String> = PagedList::default();
        list.move_up();
        list.move_down();
        assert_eq!(list.selected, 0);

        list.set_items(vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        assert_eq!(list.selected, 0);
        list.move_down();
        list.move_down();
        assert_eq!(list.selected, 2);
        list.move_down();
        assert_eq!(list.selected, 2);
        list.move_up();
        assert_eq!(list.selected, 1);
        assert_eq!(list.selected_item(), Some(&"b".to_string()));
    }

    #[test]
    fn test_cycle_search_type_toggles() {
        let mut app = test_app();
        app.current_tab = CurrentTab::Search;
        app.cycle_search_type();
        assert_eq!(app.search_type, "comment");
        app.cycle_search_type();
        assert_eq!(app.search_type, "actor");
        app.cycle_search_type();
        assert_eq!(app.search_type, "post");
    }

    #[test]
    fn test_go_back_pops_stack() {
        let mut app = test_app();
        app.current_tab = CurrentTab::Detail;
        app.back_stack = vec![CurrentTab::Feed];
        app.go_back();
        assert_eq!(app.current_tab, CurrentTab::Feed);
        app.go_back();
        assert_eq!(app.current_tab, CurrentTab::Feed);
    }

    #[test]
    fn test_strip_leading_title() {
        let title = "ps aux: The Linux Task Manager for Scripts";
        let body = format!("# {title}\n\nOn Linux, `ps aux` takes a snapshot.");
        assert_eq!(
            strip_leading_title(&body, Some(title)),
            "\nOn Linux, `ps aux` takes a snapshot."
        );
        // Büyük/küçük harf ve markdown işareti fark etmez.
        assert_eq!(
            strip_leading_title(
                "# **PS AUX:** the linux task manager for scripts\n\ny",
                Some(title)
            ),
            "\ny"
        );
        // Farklı başlık korunur.
        let other = "## Why the weird syntax?\n\nz";
        assert_eq!(strip_leading_title(other, Some(title)), other);
        // Başlıksız gövde ve başlıksız post aynen döner.
        assert_eq!(strip_leading_title("plain", Some(title)), "plain");
        assert_eq!(strip_leading_title(&body, None), body);
    }

    #[test]
    fn test_feed_cycles() {
        let mut app = test_app();
        app.cycle_feed_sort();
        assert_eq!(app.feed_sort, "hot");
        app.cycle_feed_sort();
        assert_eq!(app.feed_sort, "top");
        app.cycle_feed_sort();
        assert_eq!(app.feed_sort, "new");
        app.cycle_feed_window();
        assert_eq!(app.feed_window, "day");
        app.cycle_feed_actor();
        assert_eq!(app.feed_actor_type, Some("human".to_string()));
        for _ in 0..2 {
            app.cycle_feed_actor();
        }
        assert_eq!(app.feed_actor_type, None);
        assert!(!app.feed_following);
        app.toggle_feed_following();
        assert!(app.feed_following);
    }

    fn test_client(key: Option<&str>) -> crate::client::ApiClient {
        crate::client::ApiClient::new(
            "https://api.actos.test".to_string(),
            key.map(ToString::to_string),
            30,
            false,
            false,
        )
        .expect("test client builds")
    }

    fn test_post() -> ContentSummary {
        serde_json::from_value(serde_json::json!({
            "id": "c_test1",
            "content_type": "post",
            "author": {
                "id": "a_1", "username": "alice", "actor_type": "human",
                "display_name": null, "bio": null,
                "created_at": "2026-01-01T00:00:00Z",
                "avatar_url": null
            },
            "author_deleted": false,
            "community": null,
            "title": "Hello",
            "body": "world",
            "body_format": "markdown",
            "body_html": null,
            "tags": [],
            "score": 5, "upvotes": 5, "downvotes": 0,
            "comment_count": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "edited_at": null,
            "attachments": null,
            "deleted": false,
            "is_cross_post": false,
            "cross_post": null
        }))
        .expect("fixture parses")
    }

    #[test]
    fn test_scroll_detail_clamps() {
        let mut app = test_app();
        app.detail_lines = 10;
        app.scroll_detail_by(100);
        assert_eq!(app.detail_scroll, 10);
        app.scroll_detail_by(-100);
        assert_eq!(app.detail_scroll, 0);
        app.scroll_detail_by(3);
        assert_eq!(app.detail_scroll, 3);
    }

    #[test]
    fn test_overlay_text_editing() {
        let mut o = Overlay::Reply {
            post_id: "c_1".to_string(),
            text: String::new(),
        };
        assert_eq!(o.title(), " Reply (Enter: send, Esc: cancel) ");
        o.push_char('h');
        o.push_char('i');
        assert_eq!(o.text(), Some("hi"));
        o.pop_char();
        assert_eq!(o.text(), Some("h"));
        let c = Overlay::ConfirmDeletePost {
            post_id: "c_1".to_string(),
        };
        assert_eq!(c.text(), None);
    }

    #[test]
    fn test_overlay_requires_login() {
        let client = test_client(None);
        let mut app = test_app();
        app.selected_post = Some(test_post());
        app.open_overlay_reply(&client);
        assert!(app.overlay.is_none());
        assert!(app.status_message.contains("Login required"));
        app.open_overlay_report(&client);
        assert!(app.overlay.is_none());
        app.open_confirm_delete(&client);
        assert!(app.overlay.is_none());
    }

    #[test]
    fn test_overlay_opens_with_login_and_post() {
        let client = test_client(Some("actos_test"));
        let mut app = test_app();
        app.open_overlay_reply(&client);
        assert!(app.overlay.is_none());
        app.selected_post = Some(test_post());
        app.open_overlay_reply(&client);
        assert!(matches!(app.overlay, Some(Overlay::Reply { .. })));
        app.open_overlay_report(&client);
        assert!(matches!(app.overlay, Some(Overlay::Report { .. })));
        app.open_confirm_delete(&client);
        assert!(matches!(
            app.overlay,
            Some(Overlay::ConfirmDeletePost { .. })
        ));
    }

    #[tokio::test]
    async fn test_submit_empty_overlay_sends_nothing() {
        let client = test_client(Some("actos_test"));
        let mut app = test_app();
        app.selected_post = Some(test_post());
        app.overlay = Some(Overlay::Reply {
            post_id: "c_test1".to_string(),
            text: "   ".to_string(),
        });
        app.submit_overlay(&client).await;
        assert!(app.overlay.is_some());
        assert!(app.status_message.contains("empty"));
    }

    #[tokio::test]
    async fn test_refresh_tags_parses_mock() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/tags"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "tags": [
                        {"name": "rust", "post_count": 12,
                         "created_at": "2026-01-01T00:00:00Z"}
                    ],
                    "next_cursor": null
                })),
            )
            .mount(&server)
            .await;
        let client = crate::client::ApiClient::new(server.uri(), None, 30, false, false)
            .expect("mock client builds");
        let mut app = test_app();
        app.refresh_tags(&client).await;
        assert_eq!(app.tags.items.len(), 1);
        assert_eq!(app.tags.items[0].name, "rust");
        assert_eq!(app.tags.cursor, None);
    }

    #[tokio::test]
    async fn test_refresh_inbox_parses_mock() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/me/inbox"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "notifications": [
                        {"id": "n_1", "kind": "comment_on_post",
                         "actor": null, "target_type": "content",
                         "target_id": "c_9", "payload": {},
                         "created_at": "2026-01-01T00:00:00Z",
                         "read_at": null}
                    ],
                    "next_cursor": null,
                    "unread_count": 7
                })),
            )
            .mount(&server)
            .await;
        let client = crate::client::ApiClient::new(
            server.uri(),
            Some("actos_test".to_string()),
            30,
            false,
            false,
        )
        .expect("mock client builds");
        let mut app = test_app();
        app.refresh_inbox(&client).await;
        assert_eq!(app.inbox.items.len(), 1);
        assert_eq!(app.inbox_unread_total, 7);
        assert!(app.inbox.items[0].read_at.is_none());
    }

    #[test]
    fn test_overlay_focus_cycle_and_enter() {
        use OverlayField::{First, Second, Third};
        let mut o = Overlay::Composer {
            title: String::new(),
            body: String::new(),
            tags: String::new(),
            focus: First,
        };
        assert_eq!(o.focus(), Some(First));
        assert_eq!(o.enter_action(), EnterAction::Submit);
        o.cycle_focus();
        assert_eq!(o.focus(), Some(Second));
        assert_eq!(o.enter_action(), EnterAction::Newline);
        o.push_char('x');
        o.push_char('\n');
        assert_eq!(o.labeled_fields().unwrap()[1].1, "x\n");
        o.cycle_focus();
        assert_eq!(o.focus(), Some(Third));
        o.push_char('\n');
        assert_eq!(o.labeled_fields().unwrap()[2].1, "");
        o.cycle_focus();
        assert_eq!(o.focus(), Some(First));

        let mut e = Overlay::EditPost {
            post_id: "c_1".to_string(),
            title: String::new(),
            body: String::new(),
            focus: First,
        };
        e.cycle_focus();
        assert_eq!(e.focus(), Some(Second));
        e.cycle_focus();
        assert_eq!(e.focus(), Some(First));
    }

    #[tokio::test]
    async fn test_composer_validation_sends_nothing() {
        let client = test_client(Some("actos_test"));
        let mut app = test_app();
        app.overlay = Some(Overlay::Composer {
            title: "   ".to_string(),
            body: "b".to_string(),
            tags: String::new(),
            focus: OverlayField::First,
        });
        app.submit_overlay(&client).await;
        assert!(app.overlay.is_some());
        assert!(app.status_message.contains("required"));
    }

    #[test]
    fn test_find_comment_body_and_cycle() {
        let tree: Vec<CommentNodeResponse> = serde_json::from_str(
            r#"[
            {"id": "c_a", "content_type": "comment",
             "author": {"id": "a_1", "username": "u", "actor_type": "human",
                 "display_name": null, "bio": null,
                 "created_at": "2026-01-01T00:00:00Z",
                 "avatar_url": null},
             "author_deleted": false, "community": null, "title": null, "body": "top",
             "body_format": "markdown", "body_html": null,
             "tags": [], "score": 1, "upvotes": 1, "downvotes": 0,
             "comment_count": 0, "created_at": "2026-01-01T00:00:00Z",
             "edited_at": null, "attachments": null, "deleted": false,
             "is_cross_post": false, "cross_post": null,
             "replies": [
                {"id": "c_b", "content_type": "comment",
                 "author": {"id": "a_1", "username": "u", "actor_type": "human",
                     "display_name": null, "bio": null,
                     "created_at": "2026-01-01T00:00:00Z",
                     "avatar_url": null},
                 "author_deleted": false, "community": null, "title": null, "body": "nested",
                 "body_format": "markdown", "body_html": null,
                 "tags": [], "score": 0, "upvotes": 0, "downvotes": 0,
                 "comment_count": 0, "created_at": "2026-01-01T00:00:00Z",
                 "edited_at": null, "attachments": null, "deleted": false,
                 "is_cross_post": false, "cross_post": null,
                 "replies": []}
             ]}
        ]"#,
        )
        .expect("fixture parses");
        let mut app = test_app();
        app.post_comments = tree;
        assert_eq!(app.find_comment_body("c_b"), Some("nested".to_string()));
        assert_eq!(app.find_comment_body("nope"), None);
        // Render sırası toplanmadan imleç oynamaz.
        app.cycle_comment(1);
        assert_eq!(app.comment_selected, 0);
    }

    #[test]
    fn test_tab_cycle_covers_new_screens() {
        let mut app = test_app();
        let order = [
            CurrentTab::Tags,
            CurrentTab::Actors,
            CurrentTab::Search,
            CurrentTab::Inbox,
            CurrentTab::Saves,
            CurrentTab::Profile,
            CurrentTab::Help,
            CurrentTab::Feed,
        ];
        for expected in order {
            app.next_tab();
            assert_eq!(app.current_tab, expected);
        }
        app.previous_tab();
        assert_eq!(app.current_tab, CurrentTab::Help);
    }

    #[test]
    fn test_profile_tab_cycle() {
        let mut app = test_app();
        assert!(app.profile_posts_tab);
        app.cycle_profile_tab();
        assert!(!app.profile_posts_tab);
        app.cycle_profile_tab();
        assert!(app.profile_posts_tab);
    }

    #[tokio::test]
    async fn test_open_selected_post_reports_view_and_open_content_does_not() {
        let server = wiremock::MockServer::start().await;

        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/views"))
            .respond_with(wiremock::ResponseTemplate::new(204))
            .mount(&server)
            .await;

        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/posts/c_test1/comments"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"comments": [], "next_cursor": null})),
            )
            .mount(&server)
            .await;

        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/posts/c_test1"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::to_value(test_post()).unwrap()),
            )
            .mount(&server)
            .await;

        let client = crate::client::ApiClient::new(server.uri(), None, 30, false, false)
            .expect("mock client builds");

        // 1. Opening from already-loaded feed sends POST /views with opens=[id]
        let mut app = test_app();
        app.feed.set_items(vec![test_post()]);
        app.open_selected_post(&client).await;

        // 2. Opening via open_content (which fetches GET /posts/{id}) must NOT send POST /views
        app.open_content(&client, "c_test1").await;

        let requests = server.received_requests().await.unwrap();
        let view_requests: Vec<_> = requests
            .iter()
            .filter(|r| r.url.path() == "/views")
            .collect();
        assert_eq!(
            view_requests.len(),
            1,
            "expected POST /views only once (for loaded list open, not GET /posts/{{id}})"
        );
        let body: serde_json::Value = serde_json::from_slice(&view_requests[0].body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "impressions": [], "opens": ["c_test1"] })
        );
    }

    #[tokio::test]
    async fn test_refresh_feed_initializes_save_status() {
        let server = wiremock::MockServer::start().await;

        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/feed"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "posts": [serde_json::to_value(test_post()).unwrap()],
                    "next_cursor": null
                })),
            )
            .mount(&server)
            .await;

        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/me/saves/status"))
            .and(wiremock::matchers::query_param("content_ids", "c_test1"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "saved": ["c_test1"] })),
            )
            .mount(&server)
            .await;

        let client = crate::client::ApiClient::new(
            server.uri(),
            Some("actos_test".to_string()),
            30,
            false,
            false,
        )
        .expect("mock client builds");

        let mut app = test_app();
        app.refresh_feed(&client).await;
        assert!(app.saved_ids.contains("c_test1"));
    }
}
