use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem};

use crate::tui::app::App;
use crate::tui::mouse::MouseAction;

pub fn render_feed(frame: &mut Frame, app: &mut App, area: Rect) {
    if app.feed.items.is_empty() {
        let empty_block = Block::default()
            .title(" Feed (Empty) ")
            .borders(Borders::ALL);
        frame.render_widget(empty_block, area);
        return;
    }

    let selected = app.feed.selected;
    let items: Vec<ListItem> = app
        .feed
        .items
        .iter()
        .enumerate()
        .map(|(idx, post)| {
            let is_selected = idx == selected;
            let prefix = if is_selected { "▶ " } else { "  " };

            let title_style = if is_selected {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };

            let score_style = Style::default().fg(Color::Green);
            let author_style = Style::default().fg(Color::Cyan);

            let title_str = if post.is_cross_post {
                match &post.cross_post {
                    Some(cp) => format!("↻ {}", cp.title.as_deref().unwrap_or("(no title)")),
                    None => "↻ [unavailable]".to_string(),
                }
            } else {
                post.title.as_deref().unwrap_or("(no title)").to_string()
            };
            let community = post
                .community
                .as_ref()
                .map_or(String::new(), |c| format!(" c/{}", c.name));
            let line = Line::from(vec![
                Span::styled(prefix, Style::default().fg(Color::Yellow)),
                Span::styled(format!("{:<40}", title_str), title_style),
                Span::raw("  by "),
                Span::styled(format!("@{}", post.author.username), author_style),
                Span::styled(community, Style::default().fg(Color::Magenta)),
                Span::raw("  [Score: "),
                Span::styled(format!("{}", post.score), score_style),
                Span::raw(format!(
                    ", Comments: {}, Opens: {}]",
                    post.comment_count, post.open_count
                )),
            ]);

            ListItem::new(line)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .title(format!(
                " {} Feed [{}]{}{} ",
                if app.feed_following {
                    "Following"
                } else {
                    "Feed (Public Stream)"
                },
                app.feed_sort,
                if app.feed_sort == "top" {
                    format!("/{}", app.feed_window)
                } else {
                    String::new()
                },
                app.feed_actor_type
                    .as_deref()
                    .map(|a| format!(" @{a}"))
                    .unwrap_or_default(),
            ))
            .borders(Borders::ALL),
    );

    frame.render_widget(list, area);

    // Satır tıklama alanları: çerçeve içi, satır başına bir hücre.
    let list_top = area.y.saturating_add(1);
    let visible = (area.height.saturating_sub(2)) as usize;
    for (idx, _) in app.feed.items.iter().enumerate().take(visible) {
        app.hit_areas.push((
            Rect::new(
                area.x.saturating_add(1),
                list_top.saturating_add(idx as u16),
                area.width.saturating_sub(2),
                1,
            ),
            MouseAction::SelectFeed(idx),
        ));
    }
}
