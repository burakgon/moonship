//! Use the same rectangles for drawing, hit testing and the control channel.
use super::*;

impl Map {
    fn banner_content(&self) -> Option<(BannerTone, String)> {
        if let Some(job) = &self.pending {
            return Some((BannerTone::Busy, job.label.clone()));
        }
        match &self.feedback {
            Feedback::Error(msg) => Some((BannerTone::Error, msg.clone())),
            Feedback::Info { text, .. } => Some((BannerTone::Info, text.clone())),
            Feedback::None => None,
        }
    }

    pub fn scene(&self, size: (usize, usize), scale: f64) -> Scene {
        let px = |n: f64| (n * scale).round() as i32;
        let win_w = size.0 as i32;
        let win_h = size.1 as i32;
        let min_w = px(260.0).min(win_w.max(0));
        let max_w = px(684.0).min((win_w - px(24.0)).max(min_w));
        let w = (win_w - px(24.0)).clamp(min_w, max_w.max(min_w));
        let max_h = (win_h - px(24.0)).clamp(px(210.0).min(win_h.max(0)), win_h.max(0));

        let pad_x = if w < px(320.0) { px(14.0) } else { px(20.0) };
        let inner_w = (w - 2 * pad_x).max(0);
        let tight_h = max_h < px(340.0);
        let short = max_h < px(284.);
        let header_h = px(if short {
            38.
        } else if tight_h {
            46.
        } else {
            54.
        });
        let footer_h = px(if short {
            0.
        } else if tight_h {
            34.
        } else {
            40.
        });
        let pad_v = px(if short {
            4.
        } else if tight_h {
            10.
        } else {
            16.
        });

        let banner = self.banner_content().map(|(tone, text)| {
            let text_room = (inner_w - px(if tone == BannerTone::Busy { 40.0 } else { 24.0 })).max(px(60.0));
            let lines = self.metrics.wrap_lines(&text, text_room, scale, if short { 1 } else { 2 }, true);
            let h = if lines.len() >= 2 { px(46.0) } else { px(30.0) };
            BannerLayout { tone, lines, rect: Rect { x: 0, y: 0, width: inner_w, height: h } }
        });
        let banner_space = banner.as_ref().map_or(0, |b| b.rect.height + px(if short { 4. } else { 10. }));

        let mut shown = 0;
        let mut first = 0usize;
        let stacked_rows = inner_w < px(510.);
        let row_h = px(if stacked_rows { 100. } else { 66. });
        let row_gap = px(4.);

        let body_h = match &self.mode {
            Mode::Edit(_) => {
                let compact_form = max_h < px(370.0) + banner_space;
                let examples_h = if max_h < px(330.0) + banner_space {
                    0
                } else if compact_form {
                    px(46.0)
                } else {
                    px(68.0)
                };
                let fields_h =
                    if compact_form { px(48.0 + 10.0 + 48.0 + 10.0 + 28.0) } else { px(56.0 + 14.0 + 56.0 + 14.0 + 14.0 + 30.0) };
                fields_h + examples_h
            }
            Mode::ConfirmRemove { .. } => {
                if tight_h {
                    px(164.0)
                } else {
                    px(188.0)
                }
            }
            Mode::List if self.hosts.is_empty() => px(if tight_h { 136. } else { 178. }),
            Mode::List => {
                let pitch = row_h + row_gap;
                let available_body = (max_h - header_h - footer_h - banner_space - 2 * pad_v).max(row_h);
                let capacity = ((available_body + row_gap) / pitch.max(1)).clamp(1, 6) as usize;
                shown = self.hosts.len().min(capacity);
                let max_first = self.hosts.len().saturating_sub(shown);
                first = self.scroll.min(max_first);
                if self.cursor < first {
                    first = self.cursor;
                } else if shown > 0 && self.cursor >= first + shown {
                    first = self.cursor + 1 - shown;
                }
                first = first.min(max_first);
                shown as i32 * row_h + shown.saturating_sub(1) as i32 * row_gap
            }
        };

        let total_h = (header_h + 2 * pad_v + banner_space + body_h + footer_h).min(max_h);
        let frame = Rect { x: (win_w - w) / 2, y: ((win_h - total_h) / 2).max(0), width: w, height: total_h };

        let left = frame.x + pad_x;
        let right = frame.x + w - pad_x;
        let top = frame.y;
        let bottom = top + total_h;
        let content_top = top + header_h + pad_v;
        let content_bottom = bottom - footer_h - pad_v;

        let banner = banner.map(|mut b| {
            b.rect.x = left;
            b.rect.y = content_top;
            b
        });
        let body_top = content_top + banner_space;
        let body_avail = (content_bottom - body_top).max(0);

        let mut s = Scene {
            frame,
            scale,
            pad_x,
            header_h,
            footer_h,
            hits: Vec::new(),
            extra_describe: Vec::new(),
            rows: Vec::new(),
            stacked_rows,
            banner,
            examples_box: None,
            confirm_box: None,
            empty_box: None,
            scrollbar: None,
        };

        let mode_tag = match &self.mode {
            Mode::List if self.hosts.is_empty() => "empty",
            Mode::List => "list",
            Mode::Edit(e) if !e.saved => "add",
            Mode::Edit(e) if e.connect_failed => "retry",
            Mode::Edit(_) => "edit",
            Mode::ConfirmRemove { .. } => "confirm-remove",
        };
        s.extra_describe.push(format!("map card {} {} {} {} {mode_tag}\n", frame.x, frame.y, frame.width, frame.height));
        if let Some((tone, text)) = self.banner_content() {
            let kind = match tone {
                BannerTone::Error => "error",
                BannerTone::Busy => "pending",
                BannerTone::Info => "status",
            };
            s.extra_describe.push(format!(
                "map {kind} {} {} {} {} {}\n",
                frame.x,
                frame.y,
                frame.width,
                frame.height,
                clean_single_paragraph(&text)
            ));
        }

        // Header close button (always present).
        let close_sz = px(26.0);
        let close_rect = Rect { x: right - close_sz, y: top + (header_h - close_sz) / 2, width: close_sz, height: close_sz };
        s.hit(Action::Close, close_rect, "close", "map");

        match &self.mode {
            Mode::Edit(e) => {
                let compact_form = body_avail < px(210.0);
                let mut y = body_top;
                let label_h = px(if short {
                    17.
                } else if compact_form {
                    18.0
                } else {
                    22.0
                });
                let field_h = px(if short {
                    25.
                } else if compact_form {
                    30.0
                } else {
                    34.0
                });
                let field_gap = px(if short {
                    5.
                } else if compact_form {
                    10.0
                } else {
                    14.0
                });
                // Name field
                let name_rect = Rect { x: left, y: y + label_h, width: right - left, height: field_h };
                let name_state = if e.saved {
                    "locked"
                } else if e.focus == FieldKind::Name {
                    "active"
                } else {
                    "inactive"
                };
                s.hit(Action::Name, name_rect, "field", &format!("name {name_state} {}", e.name.value));
                y = name_rect.y + name_rect.height + field_gap;

                // Route field
                let route_rect = Rect { x: left, y: y + label_h, width: right - left, height: field_h };
                let route_state = if e.saved || e.focus == FieldKind::Route { "active" } else { "inactive" };
                s.hit(Action::Address, route_rect, "field", &format!("route {route_state} {}", e.route.value));
                y = route_rect.y + route_rect.height + px(if short { 2. } else { 10. });

                let btn_h = px(if compact_form { 28.0 } else { 30.0 });
                let btn_y = (content_bottom - btn_h).max(y + px(4.0));
                let examples_h = (btn_y - px(10.0) - y).max(0);
                if examples_h >= px(38.0) {
                    s.examples_box = Some(Rect { x: left, y, width: right - left, height: examples_h });
                }

                let save_w = match e.submit_label() {
                    "Add & Connect" => px(128.0),
                    "Save & Retry" => px(114.0),
                    _ => px(86.0),
                }
                .min((right - left) / 2);
                let cancel_w = match e.cancel_label() {
                    "Back to list" => px(102.0),
                    _ => px(80.0),
                }
                .min((right - left - save_w - px(8.0)).max(px(64.0)));
                s.hit(
                    Action::Cancel,
                    Rect { x: right - save_w - px(8.0) - cancel_w, y: btn_y, width: cancel_w, height: btn_h },
                    "cancel",
                    "map",
                );
                s.hit(Action::Save, Rect { x: right - save_w, y: btn_y, width: save_w, height: btn_h }, "save", "map");
            }
            Mode::ConfirmRemove { name, .. } => {
                let mut y = body_top + px(if short { 20. } else { 28. });
                let box_h = px(44.0);
                s.confirm_box = Some(Rect { x: left, y, width: right - left, height: box_h });
                y += box_h + px(14.0);
                let btn_h = px(30.0);
                let btn_y = if short { content_bottom - btn_h } else { (content_bottom - btn_h).max(y + px(36.0)) };
                let confirm_w = px(96.0);
                let cancel_w = px(84.0);
                s.hit(
                    Action::Cancel,
                    Rect { x: right - confirm_w - px(8.0) - cancel_w, y: btn_y, width: cancel_w, height: btn_h },
                    "cancel",
                    "map",
                );
                s.hit(
                    Action::ConfirmRemove,
                    Rect { x: right - confirm_w, y: btn_y, width: confirm_w, height: btn_h },
                    "confirm-remove",
                    name,
                );
            }
            Mode::List if self.hosts.is_empty() => {
                let empty_rect = Rect { x: left, y: body_top, width: inner_w, height: body_avail };
                s.empty_box = Some(empty_rect);
                let btn_w = px(148.0).min((empty_rect.width - px(28.0)).max(px(116.0)));
                let btn_h = px(32.0);
                s.hit(
                    Action::Add,
                    Rect {
                        x: empty_rect.x + (empty_rect.width - btn_w) / 2,
                        y: empty_rect.y + empty_rect.height - btn_h - px(14.0),
                        width: btn_w,
                        height: btn_h,
                    },
                    "add",
                    "computer",
                );
            }
            Mode::List => {
                // Prominent "+ Add computer" primary button in header.
                let add_w = if w < px(320.0) { px(120.0) } else { px(136.0) };
                let add_h = px(28.0);
                s.hit(
                    Action::Add,
                    Rect { x: close_rect.x - px(8.0) - add_w, y: top + (header_h - add_h) / 2, width: add_w, height: add_h },
                    "add",
                    "computer",
                );

                let list_h = (shown as i32 * row_h) + (shown.saturating_sub(1) as i32 * row_gap);
                let list_top = body_top + ((body_avail - list_h) / 2).max(0);

                let has_scroll = self.hosts.len() > shown;
                let scroll_gutter = if has_scroll { px(10.0) } else { 0 };
                let row_right = right - scroll_gutter;

                if has_scroll && shown > 0 {
                    let track = Rect { x: right - px(4.0), y: list_top, width: px(3.0).max(2), height: list_h.max(px(24.0)) };
                    let thumb_h = ((track.height as usize * shown) / self.hosts.len().max(1)).max(px(20.0) as usize) as i32;
                    let max_first = self.hosts.len().saturating_sub(shown).max(1);
                    let travel = (track.height - thumb_h).max(0);
                    let thumb_y = track.y + (travel * first as i32) / max_first as i32;
                    s.scrollbar = Some((track, Rect { x: track.x, y: thumb_y, width: track.width, height: thumb_h }));
                }

                for (k, host) in self.hosts.iter().skip(first).take(shown).enumerate() {
                    let i = first + k;
                    let y = list_top + k as i32 * (row_h + row_gap);
                    let row = Rect { x: left, y, width: (row_right - left).max(0), height: row_h };
                    s.rows.push(row);
                    if i == self.cursor {
                        s.extra_describe.push(format!("map selected {} {} {} {} {}\n", host.name, row.x, row.y, row.width, row.height));
                    }
                    s.hit(Action::Select(i), row, "computer", &format!("{} {} {} {}", host.name, host.state, host.address, host.detail));

                    let connected = host.state != "offline";
                    let toggle_what = if connected { "disconnect" } else { "connect" };
                    let incoming = host.state == "incoming";

                    // One action strip. Below the address on compact screens.
                    let gap = px(5.);
                    let h = px(29.);
                    let top = if stacked_rows { y + row_h - h - px(9.) } else { y + (row_h - h) / 2 };
                    let mut right = row.x + row.width - px(10.);
                    let mut button = |action, width: i32, tag| {
                        let w = width.min((right - row.x - px(6.)).max(0));
                        right -= w;
                        s.hit(action, Rect { x: right, y: top, width: w, height: h }, tag, &host.name);
                        right -= gap;
                    };
                    if !incoming {
                        button(Action::Remove(i), h, "remove");
                        button(Action::Edit(i), h, "edit");
                        button(Action::Open(i), px(56.), "open");
                    }
                    button(Action::Toggle(i), px(94.), toggle_what);
                }
            }
        }
        s
    }
}

impl Scene {
    fn hit(&mut self, action: Action, rect: Rect, what: &str, name: &str) {
        let mut parts = name.splitn(2, ' ');
        let id = parts.next().unwrap_or_default();
        self.hits.push((
            action,
            rect,
            format!("{what} {id} {} {} {} {} {}\n", rect.x, rect.y, rect.width, rect.height, parts.next().unwrap_or_default()),
        ));
    }

    pub fn describe(&self) -> String {
        let mut out = String::new();
        for line in &self.extra_describe {
            out.push_str(line);
        }
        for (_, _, desc) in &self.hits {
            out.push_str(desc);
        }
        out
    }
}
