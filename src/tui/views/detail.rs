use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::tui::app::App;
use actos_sdk::actos_types::content::CommentNodeResponse;

fn collect_comment_ids(nodes: &[CommentNodeResponse], out: &mut Vec<String>) {
    for node in nodes {
        out.push(node.content.id.clone());
        collect_comment_ids(&node.replies, out);
    }
}

fn build_comment_lines(
    node: &CommentNodeResponse,
    depth: usize,
    selected_id: &str,
    out: &mut Vec<Line>,
) {
    let indent = "  ".repeat(depth);
    let marker = if depth > 0 { "└─ " } else { "• " };

    let body = if node.content.deleted {
        "[deleted]".to_string()
    } else {
        node.content.body.clone()
    };
    let mut line = Line::from(vec![
        Span::raw(format!("{indent}{marker}")),
        Span::styled(
            format!("@{}: ", node.content.author.username),
            Style::default().fg(Color::Cyan),
        ),
        Span::raw(body),
        Span::styled(
            format!(" (+{})", node.content.score),
            Style::default().fg(Color::DarkGray),
        ),
    ]);
    if node.content.id == selected_id {
        line = line.style(Style::default().add_modifier(Modifier::REVERSED));
    }
    out.push(line);

    for reply in &node.replies {
        build_comment_lines(reply, depth + 1, selected_id, out);
    }
}

pub fn render_detail(frame: &mut Frame, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
        .split(area);

    let Some(post) = app.selected_post.clone() else {
        let empty_widget = Block::default()
            .title(" No Post Selected ")
            .borders(Borders::ALL);
        frame.render_widget(empty_widget, area);
        return;
    };

    let title_str = if post.is_cross_post {
        match &post.cross_post {
            Some(cp) => format!("↻ {}", cp.title.as_deref().unwrap_or("(no title)")),
            None => "↻ [unavailable]".to_string(),
        }
    } else {
        post.title.as_deref().unwrap_or("(no title)").to_string()
    };
    let mut post_text = vec![
        Line::from(vec![
            Span::styled(
                title_str,
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" ("),
            Span::styled(
                format!("@{}", post.author.username),
                Style::default().fg(Color::Cyan),
            ),
            Span::raw(")"),
        ]),
        Line::from(vec![
            Span::raw("Score: "),
            Span::styled(format!("{}", post.score), Style::default().fg(Color::Green)),
            Span::raw(format!(
                " | Comments: {} | Opens: {} | Impressions: {} | Created: {}",
                post.comment_count, post.open_count, post.impression_count, post.created_at
            )),
        ]),
    ];
    let is_saved = app.saved_ids.contains(&post.id);
    if is_saved {
        post_text.push(Line::from(Span::styled(
            "[Saved]",
            Style::default().fg(Color::Cyan),
        )));
    }
    if let Some(c) = &post.community {
        let mut community_spans = vec![
            Span::raw("Community: "),
            Span::styled(format!("c/{}", c.name), Style::default().fg(Color::Magenta)),
        ];
        if let Some(detail) = app
            .selected_community
            .as_ref()
            .filter(|d| d.community.name == c.name)
            && let Some(online) = detail.online_count
        {
            community_spans.push(Span::styled(
                format!(" ({online} online)"),
                Style::default().fg(Color::DarkGray),
            ));
        }
        post_text.push(Line::from(community_spans));
        if let Some(detail) = app
            .selected_community
            .as_ref()
            .filter(|d| d.community.name == c.name)
            && !detail.community.rules.is_empty()
        {
            post_text.push(Line::from(Span::styled(
                "Community Rules:",
                Style::default().fg(Color::Magenta),
            )));
            for (idx, rule) in detail.community.rules.iter().enumerate() {
                post_text.push(Line::from(format!("  {}. {}", idx + 1, rule.title)));
                if let Some(desc) = &rule.description
                    && !desc.is_empty()
                {
                    post_text.push(Line::from(Span::styled(
                        format!("     {desc}"),
                        Style::default().fg(Color::DarkGray),
                    )));
                }
            }
        }
    }
    if post.is_cross_post {
        let text = match &post.cross_post {
            Some(cp) => format!(
                "↻ cross-post of {} by @{}",
                cp.title.as_deref().unwrap_or("(no title)"),
                cp.author.username
            ),
            None => "↻ cross-post — source unavailable (deleted or private)".to_string(),
        };
        post_text.push(Line::from(Span::styled(
            text,
            Style::default().fg(Color::DarkGray),
        )));
    }
    post_text.push(Line::from(""));
    post_text.push(Line::from(crate::tui::app::strip_leading_title(
        &post.body,
        post.title.as_deref(),
    )));

    let post_len = post_text.len();
    let save_hint = if is_saved { "S/X unsave" } else { "S save" };
    let post_widget = Paragraph::new(post_text)
        .block(
            Block::default()
                .title(format!(
                    " Post Details (+/- vote, {save_hint}, r reply, E edit, D delete) "
                ))
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: true })
        .scroll((app.detail_scroll.min(app.detail_lines), 0));

    frame.render_widget(post_widget, chunks[0]);

    app.comment_order.clear();
    collect_comment_ids(&app.post_comments, &mut app.comment_order);
    if app.comment_selected >= app.comment_order.len() {
        app.comment_selected = 0;
    }
    let selected_id = app
        .comment_order
        .get(app.comment_selected)
        .cloned()
        .unwrap_or_default();

    let mut comment_lines = Vec::new();
    if app.post_comments.is_empty() {
        comment_lines.push(Line::from("No comments yet."));
    } else {
        for comment in &app.post_comments {
            build_comment_lines(comment, 0, &selected_id, &mut comment_lines);
        }
    }
    app.detail_lines = (post_len + comment_lines.len()) as u16;

    let comments_widget = Paragraph::new(comment_lines)
        .block(
            Block::default()
                .title(" Comments ([ ] select, e edit) ")
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll.min(app.detail_lines), 0));

    frame.render_widget(comments_widget, chunks[1]);
}
