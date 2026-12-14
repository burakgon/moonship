//! Use the same rectangles for drawing, hit testing and the control channel.
use super::*;

impl Map {
    fn banner_content(&self) -> Option<(BannerTone, String)> {
        if matches!(self.mode, Mode::Phone(_)) {
            return None;
        }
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
        let phone = matches!(self.mode, Mode::Phone(_));
        let header_h = px(if phone && short {
            34.
        } else if short {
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
        let pad_v = px(if phone && short {
            2.
        } else if short {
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
        let mut reserve = 0;
        let stacked_rows = inner_w < px(510.);
        let row_h = px(if stacked_rows { 100. } else { 66. });
        let row_gap = px(4.);

        let body_h = match &self.mode {
            Mode::Phone(result) => px(if result.is_err() {
                182.
            } else if inner_w >= px(452.) {
                320.
            } else {
                410.
            }),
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
            Mode::List if self.all_hosts.is_empty() && self.query.is_none() => {
                px(if tight_h { 136. } else { 178. })
            }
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
                // Keep the field and first row still as the result count changes.
                let slots = self.all_hosts.len().clamp(1, capacity);
                let full = slots as i32 * row_h + slots.saturating_sub(1) as i32 * row_gap;
                let results = if shown == 0 {
                    full.min(px(134.))
                } else {
                    shown as i32 * row_h + shown.saturating_sub(1) as i32 * row_gap
                };
                reserve = full - results;
                results
            }
        };

        let total_h = (header_h + 2 * pad_v + banner_space + body_h + footer_h).min(max_h);
        let frame = Rect {
            x: (win_w - w) / 2,
            y: ((win_h - total_h - reserve) / 2).max(0),
            width: w,
            height: total_h,
        };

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
            phone_box: None,
            scrollbar: None,
        };

        let mode_tag = match &self.mode {
            Mode::List if self.all_hosts.is_empty() && self.query.is_none() => "empty",
            Mode::List => "list",
            Mode::Phone(result) => {
                if result.is_ok() {
                    "phone"
                } else {
                    "phone-help"
                }
            }
            Mode::Edit(e) if !e.saved => "add",
            Mode::Edit(e) if e.connect_failed => "retry",
            Mode::Edit(_) => "edit",
            Mode::ConfirmRemove { .. } => "confirm-remove",
        };
        s.extra_describe.push(format!("map card {} {} {} {} {mode_tag}\n", frame.x, frame.y, frame.width, frame.height));
        if matches!(self.mode, Mode::Phone(_)) && self.pending.is_some() {
            s.extra_describe.push("phone-refreshing map\n".into());
        }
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

        // Search replaces the header. Done returns to the list.
        let close_sz = px(26.0);
        let close_rect = Rect {
            x: right - close_sz,
            y: top + (header_h - close_sz) / 2,
            width: close_sz,
            height: close_sz,
        };
        if matches!(self.mode, Mode::List)
            && let Some(query) = &self.query
        {
            let height = px(30.);
            let y = top + (header_h - height) / 2;
            let end = Rect {
                x: right - px(54.),
                y,
                width: px(54.),
                height,
            };
            let width = (end.x - px(8.) - left).max(0);
            let field = Rect {
                x: left,
                y,
                width,
                height,
            };
            s.hit(Action::Query, field, "field", "search");
            if !query.value.is_empty() || !query.composing.is_empty() {
                let clear = Rect {
                    x: left + width - height,
                    width: height,
                    ..field
                };
                s.hit(Action::ClearSearch, clear, "clear", "search");
            }
            s.hit(Action::EndSearch, end, "cancel", "search");
            if self.hosts.is_empty() {
                s.extra_describe.push(format!(
                    "no-results map {left} {body_top} {inner_w} {body_avail}\n"
                ));
                s.empty_box = Some(Rect {
                    x: left,
                    y: body_top,
                    width: inner_w,
                    height: body_avail,
                });
            }
        } else {
            s.hit(Action::Close, close_rect, "close", "map");
        }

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
            Mode::Phone(result) => {
                let gap = px(if inner_w < px(330.) { 5. } else { 10. });
                let height = px(if short { 26. } else { 32. }).min(body_avail);
                let mut button = Rect {
                    x: left,
                    y: content_bottom - height,
                    width: 0,
                    height,
                };
                let cap = if result.is_err() { 2 } else { 3 };
                let width = ((inner_w - (cap - 1) * gap) / cap).clamp(0, px(125.));
                button.width = width;
                s.hit(Action::Cancel, button, "phone-back", "map");
                button.x = (right - width).max(left);
                if result.is_ok() {
                    s.hit(Action::CopyCard, button, "phone-copy", "map");
                    button.x = (right - 2 * width - gap).max(left);
                }
                s.hit(Action::Phone, button, "phone-refresh", "map");
                let area = Rect {
                    x: left,
                    y: body_top,
                    width: inner_w,
                    height: (body_avail - height - gap).max(0),
                };
                s.phone_box = Some(area);
                if let Ok(card) = result.as_ref() {
                    let positions = PhoneLayout::fit(area, scale, card.code.side);
                    for (action, rect) in positions.choices(card, scale) {
                        let id = match action {
                            Action::PhoneNetwork(0) => "phone-first",
                            Action::PhoneNetwork(1) => "phone-network",
                            _ => "phone-both",
                        };
                        s.hit(action, rect, id, "map");
                    }
                    if let Some((qr, _)) = positions.qr {
                        s.extra_describe.push(format!(
                            "phone-code map {} {} {} {}\n",
                            qr.x, qr.y, qr.width, qr.height
                        ));
                    }
                }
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
            Mode::List if self.all_hosts.is_empty() && self.query.is_none() => {
                let empty_rect = Rect { x: left, y: body_top, width: inner_w, height: body_avail };
                s.empty_box = Some(empty_rect);
                let gap = px(10.);
                let width = px(148.).min((inner_w - gap).max(0) / 2);
                let height = px(32.).min(body_avail);
                let y = (body_top + body_avail - height - px(9.)).max(body_top);
                let center = left + (inner_w - gap) / 2;
                s.hit(
                    Action::Add,
                    Rect {
                        x: center - width,
                        y,
                        width,
                        height,
                    },
                    "add",
                    "computer",
                );
                s.hit(
                    Action::Phone,
                    Rect {
                        x: center + gap,
                        y,
                        width,
                        height,
                    },
                    "phone",
                    "map",
                );
            }
            Mode::List => {
                if self.query.is_none() {
                    let gap = px(if w < px(335.) { 5. } else { 8. });
                    let h = px(28.);
                    let y = top + (header_h - h) / 2;
                    let mut edge = close_rect.x;
                    let mut button = |action, width, label, target| {
                        edge -= width + gap;
                        s.hit(
                            action,
                            Rect {
                                x: edge,
                                y,
                                width,
                                height: h,
                            },
                            label,
                            target,
                        );
                    };
                    button(
                        Action::Add,
                        px(if w < px(484.) { 62. } else { 136. }),
                        "add",
                        "computer",
                    );
                    button(
                        Action::Phone,
                        px(if w < px(484.) { 60. } else { 118. }),
                        "phone",
                        "map",
                    );
                    let search_w = if w < px(350.) {
                        (inner_w - close_sz - 3 * gap - px(122.)).max(h)
                    } else {
                        h
                    };
                    button(Action::Search, search_w, "search", "computers");
                }

                let list_h = (shown as i32 * row_h) + (shown.saturating_sub(1) as i32 * row_gap);
                let list_top = body_top;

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

/// The quiet zone is part of the QR picture. Each square occupies
/// whole backing pixels, on both Retina and fractional Linux scales.
pub(super) struct PhoneLayout {
    pub qr: Option<(Rect, i32)>,
    pub details: Rect,
    pub network: Option<Rect>,
    pub stacked: bool,
}

impl PhoneLayout {
    /// Use the same rectangles to draw and hit-test the route selector.
    /// A narrow card or multiple addresses of one kind use the next
    /// address button. Keyboard navigation stays identical in both views.
    pub fn choices(&self, card: &phone::Card, scale: f64) -> Vec<(Action, Rect)> {
        let Some(rect) = self.network else {
            return Vec::new();
        };
        let count = card.count() as i32;
        if count < 2 {
            return Vec::new();
        }
        if count > 3
            || rect.width < ((count * 67) as f64 * scale).ceil() as i32
            || !card.distinct_networks()
        {
            return vec![(Action::PhoneNetwork(card.next(true)), rect)];
        }
        (0..count)
            .map(|i| {
                let x = rect.width * i / count;
                let width = rect.width * (i + 1) / count - x;
                (
                    Action::PhoneNetwork(i as usize),
                    Rect {
                        x: rect.x + x,
                        width,
                        ..rect
                    },
                )
            })
            .collect()
    }

    pub fn fit(area: Rect, scale: f64, modules: usize) -> Self {
        let px = |p: f64| (p * scale).round() as i32;
        let side = modules as i32 + 8;
        let stacked = area.width < px(452.) && area.height >= px(242.);
        let gap = px(if area.width < px(366.) { 9. } else { 18. });
        let available = if stacked {
            (area.height - px(110.)).min(area.width)
        } else {
            (area.width - px(if area.width < px(390.) { 120. } else { 218. }) - gap)
                .min(area.height)
        };
        let unit = available / side;
        let mut details = area;
        let qr = if unit >= 2 {
            let width = side * unit;
            let (x, y) = if stacked {
                let free = (area.height - width - px(101.)).max(0);
                let y = area.y + free / 3;
                details.y = y + width + gap / 2;
                details.height = area.y + area.height - details.y;
                (area.x + (area.width - width) / 2, y)
            } else {
                let gutter = ((area.width - width - px(300.)) / 4).clamp(0, px(24.));
                details.x += gutter + width + gap + gutter;
                details.width = area.width - width - 2 * gutter - gap;
                (area.x + gutter, area.y + (area.height - width) / 2)
            };
            Some((
                Rect {
                    x,
                    y,
                    width,
                    height: width,
                },
                unit,
            ))
        } else {
            None
        };
        let use_height = px(if stacked { 106. } else { 186. }).min(details.height);
        details.y += (details.height - use_height) / 2;
        details.height = use_height;
        let network = (details.height >= px(46.)).then(|| {
            let height = px(30.).min(details.height);
            let width = details.width.min(px(264.));
            let x = if stacked {
                details.x + (details.width - width) / 2
            } else {
                details.x
            };
            Rect {
                x,
                y: details.y + details.height - height,
                width,
                height,
            }
        });
        Self {
            qr,
            details,
            network,
            stacked,
        }
    }
}
