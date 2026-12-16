//! The Computers map, route editor and confirmation dialog.
use super::*;

struct Palette {
    accent: Rgb,
    accent_text: Rgb,
    green: Rgb,
    green_text: Rgb,
    amber: Rgb,
    amber_text: Rgb,
    danger: Rgb,
    danger_text: Rgb,
}

impl Palette {
    fn for_theme(theme: &Theme) -> Self {
        let dark = theme.is_dark();
        let accent = theme.chrome.status[1];
        let green = theme.chrome.status[3];
        let amber = theme.chrome.status[2];
        let danger = theme.chrome.status[4];
        Self {
            accent,
            accent_text: if dark { [104, 178, 255] } else { [0, 98, 209] },
            green,
            green_text: if dark { [72, 214, 151] } else { [18, 128, 68] },
            amber,
            amber_text: if dark { [255, 184, 77] } else { [164, 90, 0] },
            danger,
            danger_text: if dark { [255, 107, 99] } else { [201, 34, 28] },
        }
    }
}

fn tint([r, g, b]: Rgb, a: u8) -> Rgba {
    [r, g, b, a]
}

fn outlined(rect: Rect, edge: (f64, i32), scale: f64, stroke: Rgba, base: Rgb, fill: Option<Rgba>, out: &mut Vec<Mark<'_>>) {
    let (radius, border) = edge;
    out.push(card::filled(rect, radius, scale, stroke));
    let inner =
        Rect { x: rect.x + border, y: rect.y + border, width: (rect.width - 2 * border).max(0), height: (rect.height - 2 * border).max(0) };
    let inner_r = (radius - border as f64 / scale).max(0.0);
    out.push(card::filled(inner, inner_r, scale, tint(base, 255)));
    if let Some(fill) = fill {
        out.push(card::filled(inner, inner_r, scale, fill));
    }
}

fn return_key_hint() -> &'static str {
    if cfg!(target_os = "linux") { "Enter" } else { "↩" }
}

fn delete_key_hint() -> &'static str {
    if cfg!(target_os = "linux") { "Del" } else { "⌫" }
}

impl Scene {
    pub fn marks(&self, model: &Map, theme: &Theme, size: (usize, usize), out: &mut Vec<Mark<'_>>) {
        let scale = self.scale;
        let px = |n: f64| (n * scale).round() as i32;
        let chrome = &theme.chrome;
        let pal = Palette::for_theme(theme);
        let dark = theme.is_dark();
        let ink = chrome.label;
        let dim = chrome.secondary;
        let card_bg = chrome.card;
        let one = px(0.5).max(1);

        let fill = |x, y, width, height, r, color| card::filled(Rect { x, y, width, height }, r, scale, color);
        let label = |text: &str, style, x, y, width: i32, color, align| Mark::Label {
            text: text.to_owned().into(),
            x,
            y,
            width: width.max(0) as u16,
            color,
            align,
            style,
        };

        let f = self.frame;
        let left = f.x + self.pad_x;
        let right = f.x + f.width - self.pad_x;
        let bottom = f.y + f.height;
        let spin_step = model
            .pending
            .as_ref()
            .map_or(0, |job| ((job.started.elapsed().as_micros() / icons::STEP.as_micros()) % u128::from(icons::TURN)) as u8);

        // Backdrop scrim and card frame.
        out.push(fill(0, 0, size.0 as i32, size.1 as i32, 0.0, [0, 0, 0, if dark { 112 } else { 72 }]));
        card::frame(f, scale, theme, out);

        // Header icon, title, subtle live summary, and divider.
        let heading = match &model.mode {
            Mode::List => "Computers",
            Mode::Phone(_) => "Connect phone",
            Mode::Edit(e) if !e.saved => "Add computer",
            Mode::Edit(e) if e.connect_failed => "Connect computer",
            Mode::Edit(_) => "Edit route",
            Mode::ConfirmRemove { .. } => "Remove computer",
        };
        let title = if f.width < px(355.) { Style::Heading } else { Style::Dialog };
        let heading_right = match &model.mode {
            Mode::List if !model.all_hosts.is_empty() => self
                .hits
                .iter()
                .find(|(action, ..)| *action == Action::Search)
                .map_or(right - px(176.), |(_, rect, _)| rect.x - px(8.)),
            _ => right - px(36.),
        };
        if !matches!(model.mode, Mode::List) || model.query.is_none() && heading_right > left {
            out.push(label(
                heading,
                title,
                left,
                f.y + self.header_h / 2 + px(5.),
                heading_right - left,
                ink,
                Align::Start,
            ));
            if matches!(model.mode, Mode::List)
                && !model.hosts.is_empty()
                && heading_right - left >= px(270.)
            {
                let online = model
                    .hosts
                    .iter()
                    .filter(|h| matches!(h.state.as_str(), "online" | "incoming"))
                    .count();
                let caption = format!(
                    "{online} online · {} saved",
                    model.hosts.iter().filter(|h| h.state != "incoming").count()
                );
                out.push(label(
                    &caption,
                    Style::Note,
                    left + px(114.),
                    f.y + self.header_h / 2 + px(4.5),
                    heading_right - left - px(114.),
                    dim,
                    Align::Start,
                ));
            }
        }
        out.push(fill(f.x, f.y + self.header_h, f.width, one, 0.0, chrome.rule));

        // Optional inline feedback / error / pending progress banner.
        if let Some(banner) = &self.banner {
            let r = banner.rect;
            let (stroke, bg, fg) = match banner.tone {
                BannerTone::Error => {
                    (tint(pal.danger, if dark { 120 } else { 96 }), tint(pal.danger, if dark { 30 } else { 20 }), pal.danger_text)
                }
                BannerTone::Busy => {
                    (tint(pal.accent, if dark { 116 } else { 90 }), tint(pal.accent, if dark { 28 } else { 18 }), pal.accent_text)
                }
                BannerTone::Info => {
                    (tint(pal.green, if dark { 110 } else { 90 }), tint(pal.green, if dark { 26 } else { 18 }), pal.green_text)
                }
            };
            outlined(r, (8.0, one), scale, stroke, card_bg, Some(bg), out);
            let mut text_x = r.x + px(11.0);
            if banner.tone == BannerTone::Busy {
                out.push(Mark::Icon {
                    icon: Icon::Spinner(spin_step),
                    side: px(14.0).max(1) as u16,
                    x: r.x + px(10.0),
                    y: r.y + (r.height - px(14.0)) / 2,
                    color: tint(fg, 255),
                });
                text_x += px(20.0);
            }
            let text_w = (r.x + r.width - px(10.0) - text_x).max(0);
            if banner.lines.len() >= 2 {
                out.push(label(&banner.lines[0], Style::Note, text_x, r.y + px(19.0), text_w, fg, Align::Start));
                out.push(label(&banner.lines[1], Style::Note, text_x, r.y + px(37.0), text_w, fg, Align::Start));
            } else if let Some(line) = banner.lines.first() {
                out.push(label(line, Style::Note, text_x, r.y + r.height / 2 + px(4.5), text_w, fg, Align::Start));
            }
        }

        if let Some(area) = self.phone_box {
            draw_phone(area, model, theme, &mut card::Paint { marks: out, scale });
        }
        if let Some(empty) = self.empty_box
            && model.query.is_some()
        {
            let mut p = card::Paint { marks: out, scale };
            let center = empty.y + empty.height / 2;
            if empty.height >= px(104.) {
                p.icon(
                    Rect {
                        x: empty.x,
                        y: center - px(46.),
                        width: empty.width,
                        height: px(22.),
                    },
                    Icon::Search,
                    dim,
                );
            }
            p.text(
                Rect {
                    y: center - px(20.),
                    height: px(21.),
                    ..empty
                },
                "No matching computers",
                Style::Heading,
                Align::Center,
                ink,
            );
            let tip = if empty.width >= px(280.) {
                "Try a different name, account or port."
            } else {
                "Try another name or port."
            };
            p.text(
                Rect {
                    y: center + px(3.),
                    height: px(19.),
                    ..empty
                },
                tip,
                Style::Message,
                Align::Center,
                dim,
            );
        } else if let Some(empty) = self.empty_box {
            let mut p = card::Paint { marks: out, scale };
            let mut y = empty.y;
            if empty.height >= px(154.) {
                let device = Rect { x: empty.x + (empty.width - px(38.)) / 2, y, width: px(38.), height: px(38.) };
                p.fill(device, 12., chrome.group);
                p.icon(device, Icon::Server, pal.accent_text);
                y += px(48.);
            }
            p.text(
                Rect {
                    y,
                    height: px(24.),
                    ..empty
                },
                "Connect your devices",
                Style::Heading,
                Align::Center,
                ink,
            );
            let intro = if empty.width < px(370.) {
                "Open a remote terminal or connect this computer to your phone."
            } else {
                "Open a terminal on another computer or use your phone to work on this one."
            };
            let lines = model.metrics.wrap_lines(intro, empty.width.min(px(340.)), scale, 2, false);
            for (index, line) in lines.iter().enumerate() {
                p.text(Rect { y: y + px(29. + index as f64 * 18.), height: px(18.), ..empty }, line, Style::Message, Align::Center, dim);
            }
        }

        // Edit / Add concrete examples inset card.
        if let Some(ex_box) = self.examples_box
            && let Mode::Edit(e) = &model.mode
        {
            outlined(ex_box, (8.0, one), scale, chrome.rule, card_bg, Some(chrome.group), out);
            let gx = ex_box.x + px(11.0);
            let gw = (ex_box.width - px(22.0)).max(0);
            out.push(label(
                "studio   ·   alice@10.0.0.12   ·   dev@box --port 2222",
                Style::Code,
                gx,
                ex_box.y + px(18.0),
                gw,
                dim,
                Align::Start,
            ));
            let opt_text = if ex_box.width >= px(430.0) {
                "--port N  --identity /path/to/key  --host-key-alias name  --bin /path"
            } else {
                "--port, --identity, --host-key-alias, --bin"
            };
            out.push(label(opt_text, Style::Note, gx, ex_box.y + px(36.0), gw, dim, Align::Start));
            if ex_box.height >= px(58.0) {
                let note = if !e.saved {
                    "Moonship saves this computer and connects using your SSH keys."
                } else if e.connect_failed {
                    "Your computer is saved. Check the address and SSH key, then retry."
                } else {
                    "Updating the route stops the active Bridge worker. Remote Terminals stay running."
                };
                out.push(label(note, Style::Note, gx, ex_box.y + px(55.0), gw, dim, Align::Start));
            }
        }

        // Remove confirmation details.
        if let Mode::ConfirmRemove { name, address, connected } = &model.mode
            && let Some(cbox) = self.confirm_box
        {
            let title_y = cbox.y - px(10.0);
            out.push(label(&format!("Remove “{name}”?"), Style::Heading, left, title_y, right - left, ink, Align::Start));
            outlined(cbox, (8.0, one), scale, chrome.rule, chrome.window, None, out);
            out.push(label(name, Style::Title, cbox.x + px(12.0), cbox.y + px(19.0), cbox.width - px(24.0), ink, Align::Start));
            out.push(label(address, Style::Code, cbox.x + px(12.0), cbox.y + px(35.0), cbox.width - px(24.0), dim, Align::Start));
            let line1_y = cbox.y + cbox.height + px(if self.footer_h == 0 { 15. } else { 22. });
            out.push(label(
                if self.footer_h == 0 { "Remote programs keep running." } else { "Remove the saved SSH route from this computer." },
                Style::Entry,
                left,
                line1_y,
                right - left,
                ink,
                Align::Start,
            ));
            let line2 = if *connected {
                "Disconnects first. Programs running on the remote computer keep running."
            } else {
                "Programs running on the remote computer are not affected."
            };
            out.push(label(
                if self.footer_h == 0 { "" } else { line2 },
                Style::Note,
                left,
                line1_y + px(20.0),
                right - left,
                dim,
                Align::Start,
            ));
        }

        // Optional vertical scrollbar indicator for long host lists.
        if let Some((track, thumb)) = self.scrollbar {
            out.push(card::filled(track, 2.0, scale, chrome.group));
            out.push(card::filled(thumb, 2.0, scale, chrome.rule));
        }

        // Draw every interactive control (rows, inputs, buttons).
        for &(action, r, _) in &self.hits {
            let busy = !model.enabled(action);
            let hot = !busy && Some(action) == model.hover;
            let down = !busy && Some(action) == model.pressed;
            match action {
                Action::Select(i) => {
                    let Some(h) = model.hosts.get(i) else {
                        continue;
                    };
                    let host_busy = model.pending.as_ref().is_some_and(|j| j.host.as_deref() == Some(h.name.as_str()));
                    let (dot_color, status_color) = match h.state.as_str() {
                        "online" | "incoming" => (pal.green, pal.green_text),
                        "connecting" | "retrying" => (pal.amber, pal.amber_text),
                        "offline" if !h.detail.is_empty() => (pal.danger, pal.danger_text),
                        _ => (dim, dim),
                    };
                    let mut p = card::Paint { marks: out, scale };
                    if model.cursor == i || hot {
                        p.fill(r, 10., if hot { chrome.focus } else { chrome.group });
                    }
                    let cy = if self.stacked_rows { r.y + px(31.) } else { r.y + r.height / 2 };
                    let device = Rect { x: r.x + px(12.), y: cy - px(17.), width: px(34.), height: px(34.) };
                    let online = matches!(h.state.as_str(), "online" | "incoming");
                    let narrow = self.stacked_rows && r.width < px(306.);
                    let x = if narrow {
                        device.x
                    } else {
                        p.fill(
                            device,
                            10.,
                            if online {
                                tint(dot_color, 26)
                            } else {
                                chrome.tile
                            },
                        );
                        p.icon(
                            device,
                            if h.state == "incoming" {
                                Icon::Monitor
                            } else {
                                Icon::Server
                            },
                            if online { status_color } else { ink },
                        );
                        device.x + device.width + px(11.)
                    };
                    let end = r.x + r.width
                        - px(if self.stacked_rows {
                            12.
                        } else if h.state == "incoming" {
                            120.
                        } else {
                            250.
                        });
                    let w = (end - x).max(0);
                    let name = if h.state == "incoming" { format!("SSH client {}", h.name) } else { h.name.clone() };
                    let status = match h.state.as_str() {
                        "offline" if !h.detail.is_empty() => "Failed",
                        "online" => "Online",
                        "retrying" => "Retrying",
                        "incoming" => "Incoming",
                        "connecting" => "Connecting",
                        _ => "Offline",
                    };
                    let status_w =
                        (model.metrics.width_px(status, scale, true) + px(23.)).min(w / 2);
                    let badge = Rect {
                        x: end - status_w,
                        y: cy - px(19.),
                        width: status_w,
                        height: px(19.),
                    };
                    let icon = Rect {
                        width: px(14.),
                        ..badge
                    };
                    if host_busy || matches!(h.state.as_str(), "connecting" | "retrying") {
                        p.icon(icon, Icon::Spinner(spin_step), pal.amber);
                    } else {
                        p.fill(p.inset(icon, 4., 7.), 3., tint(dot_color, if dot_color == dim { 150 } else { 255 }));
                    }
                    p.text(
                        Rect { x: badge.x + px(18.), width: status_w - px(18.), ..badge },
                        status,
                        Style::Note,
                        Align::Start,
                        status_color,
                    );
                    let text = Rect { x, y: cy - px(19.), width: (w - status_w - px(10.)).max(0), height: px(19.) };
                    p.text(text, &name, Style::Title, Align::Start, ink);
                    let address = computer_address(h);
                    let addr = Rect {
                        x,
                        y: cy + px(1.),
                        width: w,
                        height: px(19.),
                    };
                    if address != h.address
                        && model.metrics.width_px(&address, scale, true) + px(4.) > w
                        && let Some((host, port)) = address.rsplit_once(':')
                    {
                        // Two logins may differ only by port. Keep the
                        // distinguishing suffix in view even on a narrow row.
                        let suffix = format!(":{port}");
                        let suffix_w = model.metrics.width_px(&suffix, scale, true) + px(2.);
                        let host_w = (w - suffix_w).max(0);
                        p.text(
                            Rect {
                                width: host_w,
                                ..addr
                            },
                            host,
                            Style::Note,
                            Align::Start,
                            dim,
                        );
                        p.text(
                            Rect {
                                x: x + host_w,
                                width: suffix_w,
                                ..addr
                            },
                            &suffix,
                            Style::Note,
                            Align::End,
                            dim,
                        );
                    } else {
                        let detail = if h.detail.is_empty() {
                            address
                        } else {
                            format!("{} · {}", address, clean_single_paragraph(&h.detail))
                        };
                        p.text(addr, &detail, Style::Note, Align::Start, dim);
                    }
                }
                Action::Edit(_) | Action::Remove(_) => {
                    let remove = matches!(action, Action::Remove(_));
                    let mut p = card::Paint { marks: out, scale };
                    if hot || down {
                        p.fill(r, 7., if remove { tint(pal.danger, 32) } else { chrome.focus });
                    }
                    p.icon(
                        r,
                        if remove { Icon::Trash } else { Icon::Pencil },
                        if !hot {
                            dim
                        } else if remove {
                            pal.danger_text
                        } else {
                            ink
                        },
                    );
                }
                Action::Search | Action::ClearSearch => {
                    let mut p = card::Paint { marks: out, scale };
                    let clear = action == Action::ClearSearch;
                    if hot || down || (!clear && r.width >= px(52.)) {
                        p.fill(
                            r,
                            7.,
                            if hot || down {
                                chrome.focus
                            } else {
                                chrome.tile
                            },
                        );
                    }
                    if !clear && r.width >= px(67.) {
                        let origin = r.x + (r.width - px(60.)) / 2;
                        p.icon(
                            Rect {
                                x: origin,
                                width: px(24.),
                                ..r
                            },
                            Icon::Search,
                            ink,
                        );
                        p.text(
                            Rect {
                                x: origin + px(24.),
                                width: px(36.),
                                ..r
                            },
                            "Find",
                            Style::Entry,
                            Align::Center,
                            ink,
                        );
                    } else {
                        p.icon(
                            r,
                            if clear { Icon::Close } else { Icon::Search },
                            if hot { ink } else { dim },
                        );
                    }
                }
                Action::Name | Action::Address | Action::Query => {
                    let is_route = action == Action::Address;
                    let searching = action == Action::Query;
                    let locked =
                        action == Action::Name && matches!(&model.mode, Mode::Edit(e) if e.saved);
                    let active =
                        !busy && model.editing().is_some_and(|(target, _)| target == action);
                    let field = match (&model.mode, action) {
                        (Mode::Edit(e), Action::Name) => &e.name,
                        (Mode::Edit(e), Action::Address) => &e.route,
                        (Mode::List, Action::Query) => {
                            model.query.as_ref().expect("search field is visible")
                        }
                        _ => continue,
                    };

                    if !searching {
                        // Field label and subtle right-side context hint.
                        let field_title = if is_route {
                            "SSH address or alias"
                        } else {
                            "Name"
                        };
                        out.push(label(
                            field_title,
                            Style::Title,
                            r.x,
                            r.y - px(6.0),
                            r.width / 2,
                            ink,
                            Align::Start,
                        ));
                        if locked {
                            let badge_w = px(82.0);
                            let badge = Rect {
                                x: r.x + r.width - badge_w,
                                y: r.y - px(20.0),
                                width: badge_w,
                                height: px(16.0),
                            };
                            out.push(card::filled(
                                badge,
                                8.0,
                                scale,
                                tint(pal.green, if dark { 32 } else { 22 }),
                            ));
                            out.push(label(
                                "Saved Bridge",
                                Style::Caption,
                                badge.x,
                                badge.y + px(12.0),
                                badge.width,
                                pal.green_text,
                                Align::Center,
                            ));
                        } else if r.width >= px(320.0) {
                            let hint = if is_route {
                                "Uses your ~/.ssh/config and keys"
                            } else {
                                "Short label in Moonship"
                            };
                            out.push(label(
                                hint,
                                Style::Note,
                                r.x + r.width / 2,
                                r.y - px(6.0),
                                r.width / 2,
                                dim,
                                Align::End,
                            ));
                        }
                    }

                    // Input box frame.
                    let border_color = if active {
                        tint(pal.accent, 240)
                    } else if hot && !locked {
                        tint(ink, if dark { 70 } else { 60 })
                    } else {
                        chrome.rule
                    };
                    let border_w = if active { px(1.5).max(1) } else { one };
                    let field_bg = if locked { card_bg } else { chrome.window };
                    let field_overlay = if locked { Some(chrome.tile) } else { None };
                    outlined(r, (7.5, border_w), scale, border_color, field_bg, field_overlay, out);

                    if searching {
                        let mut p = card::Paint { marks: out, scale };
                        p.icon(
                            Rect {
                                width: r.height,
                                ..r
                            },
                            Icon::Search,
                            dim,
                        );
                    }
                    let r = field_bounds(action, r, field, scale);
                    let pad = px(10.0);
                    let text_x = r.x + pad;
                    let text_room = (r.width - 2 * pad).max(1);
                    let text_y = r.y + r.height / 2 + px(4.5);
                    let caret_h = px(17.0);
                    let caret_y = r.y + (r.height - caret_h) / 2;

                    let (display, display_cursor) = if active {
                        display_with_composing(
                            &field.value,
                            field.cursor,
                            &field.composing,
                            field.composing_cursor,
                        )
                    } else {
                        (field.value.clone(), field.cursor)
                    };

                    if display.is_empty() {
                        let placeholder = if searching && text_room >= px(220.) {
                            "Search by name, account or port"
                        } else if searching && text_room >= px(144.) {
                            "Search computers"
                        } else if searching {
                            "Search"
                        } else if is_route {
                            "alice@studio.local  or  studio-alias"
                        } else {
                            "studio"
                        };
                        out.push(label(
                            placeholder,
                            Style::Entry,
                            text_x,
                            text_y,
                            text_room,
                            dim,
                            Align::Start,
                        ));
                        if active {
                            out.push(fill(text_x, caret_y, px(1.5).max(1), caret_h, 0.5, tint(theme.cursor, 255)));
                        }
                    } else {
                        let vp = field_viewport(&model.metrics, &display, display_cursor, text_room, scale);
                        let visible = &display[vp.start..vp.end];

                        // Selection highlight behind text.
                        if active
                            && field.composing.is_empty()
                            && let Some((sel_a, sel_b)) = field.selection()
                        {
                            let ca = sel_a.clamp(vp.start, vp.end);
                            let cb = sel_b.clamp(vp.start, vp.end);
                            if cb > ca {
                                let x0 = text_x + model.metrics.width_px(&display[vp.start..ca], scale, false);
                                let x1 = text_x + model.metrics.width_px(&display[vp.start..cb], scale, false);
                                let sw = (x1 - x0).max(px(4.0)).min(text_room - (x0 - text_x));
                                out.push(fill(x0, caret_y, sw.max(0), caret_h, 3.0, tint(theme.selection, 235)));
                            }
                        }

                        // IME preedit underline if composing.
                        if active && !field.composing.is_empty() {
                            let start = clamp_char_boundary(&field.value, field.cursor);
                            let comp_start = start.clamp(vp.start, vp.end);
                            let comp_end = (start + field.composing.len()).clamp(vp.start, vp.end);
                            if comp_end > comp_start {
                                let ux0 = text_x + model.metrics.width_px(&display[vp.start..comp_start], scale, false);
                                let ux1 = text_x + model.metrics.width_px(&display[vp.start..comp_end], scale, false);
                                out.push(fill(ux0, text_y + px(2.5), (ux1 - ux0).max(0), px(1.0).max(1), 0.0, tint(pal.accent, 220)));
                            }
                        }

                        out.push(label(visible, Style::Entry, text_x, text_y, text_room, if locked { dim } else { ink }, Align::Start));

                        // Crisp drawn caret bar (when focused and no non-empty selection).
                        if active && (field.selection().is_none() || !field.composing.is_empty()) {
                            let cx = text_x + model.metrics.width_px(&display[vp.start..display_cursor], scale, false).min(text_room);
                            out.push(fill(cx, caret_y, px(1.5).max(1), caret_h, 0.5, tint(theme.cursor, 255)));
                        }
                    }
                }
                Action::Close => {
                    if hot || down {
                        out.push(card::filled(r, 7.0, scale, if down { chrome.rule } else { chrome.tile }));
                    }
                    out.push(Mark::Icon {
                        icon: Icon::Close,
                        side: px(14.0).max(1) as u16,
                        x: r.x + (r.width - px(14.0)) / 2,
                        y: r.y + (r.height - px(14.0)) / 2,
                        color: tint(if hot { ink } else { dim }, 255),
                    });
                }
                Action::PhoneNetwork(_) => {} // Drawn with the QR card.
                Action::Add
                | Action::EndSearch
                | Action::Save
                | Action::Cancel
                | Action::ConfirmRemove
                | Action::Open(_)
                | Action::Toggle(_)
                | Action::Phone
                | Action::CopyCard => {
                    let (title, style) = match action {
                        Action::EndSearch => ("Done", ButtonStyle::AccentTint),
                        Action::Add => (if r.width < px(125.) { "+ Add" } else { "+  Add computer" }, ButtonStyle::Primary),
                        Action::Phone => {
                            let caption = if matches!(&model.mode, Mode::Phone(result) if result.is_err())
                            {
                                "Try again"
                            } else if matches!(model.mode, Mode::Phone(_)) {
                                "Refresh"
                            } else if r.width < px(103.) {
                                "Phone"
                            } else {
                                "Connect phone"
                            };
                            (caption, ButtonStyle::Secondary)
                        }
                        Action::CopyCard => {
                            let caption = match &model.feedback {
                                Feedback::Info { .. } => "Copied",
                                _ if r.width < px(85.) => "Copy",
                                _ => "Copy code",
                            };
                            (caption, ButtonStyle::Primary)
                        }
                        Action::Save => {
                            let text = match &model.mode {
                                Mode::Edit(e) if busy => {
                                    if e.saved {
                                        "Connecting…"
                                    } else {
                                        "Saving…"
                                    }
                                }
                                Mode::Edit(e) => e.submit_label(),
                                _ => "Save",
                            };
                            (text, ButtonStyle::Primary)
                        }
                        Action::Cancel => {
                            let text = match &model.mode {
                                Mode::Edit(e) => e.cancel_label(),
                                Mode::Phone(_) => "Back",
                                _ => "Cancel",
                            };
                            (text, ButtonStyle::Secondary)
                        }
                        Action::ConfirmRemove => (if busy { "Removing…" } else { "Remove" }, ButtonStyle::DangerPrimary),
                        Action::Open(_) => ("Open", ButtonStyle::AccentTint),
                        Action::Toggle(i) => {
                            let offline = model.hosts.get(i).is_some_and(|h| h.state == "offline");
                            (if offline { "Connect" } else { "Disconnect" }, ButtonStyle::Secondary)
                        }
                        _ => unreachable!(),
                    };

                    let radius = 7.0;
                    let text_color = match style {
                        ButtonStyle::Primary | ButtonStyle::DangerPrimary => {
                            let danger = style == ButtonStyle::DangerPrimary;
                            let base = if danger { pal.danger } else { ink };
                            out.push(card::filled(
                                r,
                                radius,
                                scale,
                                tint(
                                    base,
                                    if busy {
                                        130
                                    } else if hot || down {
                                        212
                                    } else {
                                        255
                                    },
                                ),
                            ));
                            if danger { [255; 3] } else { card_bg }
                        }
                        ButtonStyle::AccentTint | ButtonStyle::Secondary => {
                            let open = style == ButtonStyle::AccentTint;
                            if hot || down || !open {
                                out.push(card::filled(r, radius, scale, if hot || down { chrome.focus } else { chrome.tile }));
                            }
                            if busy {
                                dim
                            } else if open {
                                pal.accent_text
                            } else {
                                ink
                            }
                        }
                    };

                    let font_style = if r.height <= px(24.0) { Style::Note } else { Style::Entry };
                    let text_base = r.y + r.height / 2 + px(if r.height <= px(24.0) { 4.2 } else { 4.8 });
                    out.push(label(title, font_style, r.x + px(4.0), text_base, (r.width - px(8.0)).max(0), text_color, Align::Center));
                }
            }
        }

        // Footer divider, platform-native shortcut hints, and list position.
        if self.footer_h == 0 {
            return;
        }
        let footer_top = bottom - self.footer_h;
        out.push(fill(f.x, footer_top, f.width, one, 0.0, chrome.rule));
        let foot_base = footer_top + self.footer_h / 2 + px(4.5);
        let ret = return_key_hint();
        let del = delete_key_hint();

        let show_count = matches!(model.mode, Mode::List) && !model.hosts.is_empty();
        let count_w = if show_count { px(52.0) } else { 0 };
        let hint_w = (right - left - count_w).max(0);

        let footer_hint = match (&model.hover, &model.mode) {
            (Some(Action::Search), _) => {
                if cfg!(target_os = "macos") { "Find a computer    ⌘F".into() } else { "Find a computer    Ctrl F".into() }
            }
            (Some(Action::ClearSearch), _) => "Clear search".into(),
            (Some(Action::Phone), Mode::List) => {
                "Show a QR code to set up this computer on your phone.".into()
            }
            (_, Mode::Phone(_)) if model.pending.is_some() => "Refreshing addresses…".into(),
            (Some(Action::PhoneNetwork(_)), _) => {
                if hint_w >= px(355.) {
                    "Use ← or → to choose which addresses to share.".into()
                } else {
                    "← →  Change network".into()
                }
            }
            (Some(Action::Edit(i)), _) => format!(
                "Edit SSH settings for {}",
                model.hosts.get(*i).map_or("", |h| &h.name)
            ),
            (Some(Action::Remove(i)), _) => format!(
                "Remove {} from this computer",
                model.hosts.get(*i).map_or("", |h| &h.name)
            ),
            (Some(Action::Select(i)), _)
                if model.hosts.get(*i).is_some_and(|h| !h.detail.is_empty()) =>
            {
                clean_single_paragraph(&model.hosts[*i].detail)
            }
            _ => match &model.mode {
                Mode::Edit(e) if !e.saved => {
                    if hint_w >= px(360.0) {
                        format!("Tab Switch field    {ret} Add & Connect    Esc Cancel")
                    } else {
                        format!("Tab Next    {ret} Add    Esc Cancel")
                    }
                }
                Mode::Edit(e) if e.connect_failed => {
                    format!("{ret} {}    Esc Back to list", e.submit_label())
                }
                Mode::Phone(_) => match &model.feedback {
                    Feedback::Info { .. } if hint_w < px(230.) => "Copied. Paste on your phone.".into(),
                    Feedback::Info { text, .. } | Feedback::Error(text) => text.clone(),
                    _ if matches!(&model.mode, Mode::Phone(result) if result.is_err()) => {
                        "You can still add a computer manually on your phone.".into()
                    }
                    _ if hint_w < px(355.) => "Sign in on your phone.".into(),
                    _ => "This code contains the address and host key fingerprints. Sign in on your phone.".into(),
                },
                Mode::Edit(_) => format!("{ret} Save    Esc Cancel"),
                Mode::ConfirmRemove { .. } => format!("{ret} Remove    Esc Cancel"),
                Mode::List if model.query.is_some() => {
                    if model.hosts.is_empty() { "Esc Back to computers".into() }
                    else if model.hosts.get(model.cursor).is_some_and(|h| h.state == "incoming") { "↑↓ Select    Esc Back".into() }
                    else if hint_w < px(253.) { format!("↑↓    {ret} Open    Esc Back") }
                    else { format!("↑↓ Select    {ret} Open    Esc Back to computers") }
                }
                Mode::List if model.hosts.is_empty() => {
                    if hint_w >= px(430.0) {
                        format!("Disconnecting keeps remote Terminals running.    {ret} or + Add    Esc Close")
                    } else {
                        format!("{ret} Add computer    Esc Close")
                    }
                }
                Mode::List => {
                    let incoming = model.hosts.get(model.cursor).is_some_and(|h| h.state == "incoming");
                    if incoming {
                        if hint_w >= px(340.0) {
                            "↑↓ Select    Space Disconnect client    Esc Close".into()
                        } else {
                            "↑↓ Select    Space Disconnect    Esc".into()
                        }
                    } else if hint_w >= px(470.0) {
                        format!("↑↓ Select    {ret} Open    Space Toggle    E Edit    {del} Remove")
                    } else if hint_w >= px(320.0) {
                        format!("↑↓ Select    {ret} Open    Space Toggle    Esc Close")
                    } else {
                        format!("↑↓    {ret} Open    Space    Esc")
                    }
                }
            },
        };

        out.push(label(&footer_hint, Style::Note, left, foot_base, hint_w, dim, Align::Start));
        if show_count {
            out.push(label(
                &format!("{} / {}", model.cursor + 1, model.hosts.len()),
                Style::Note,
                right - count_w,
                foot_base,
                count_w,
                dim,
                Align::End,
            ));
        }
    }
}

// Draw solid horizontal runs of dark modules. Keeping the white border
// inside the same square makes the code independent of the app theme.
fn draw_code(paint: &mut card::Paint<'_, '_>, code: &qr::Code, square: Rect, unit: i32) {
    paint.fill(square, 0., [255; 4]);
    for (y, row) in code.modules.chunks_exact(code.side).enumerate() {
        let mut x = 0;
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] {
                x += 1;
            }
            paint.fill(
                Rect {
                    x: square.x + (start as i32 + 4) * unit,
                    y: square.y + (y as i32 + 4) * unit,
                    width: (x - start) as i32 * unit,
                    height: unit,
                },
                0.,
                [0, 0, 0, 255],
            );
        }
    }
}

fn draw_phone(area: Rect, model: &Map, theme: &Theme, p: &mut card::Paint<'_, '_>) {
    let Mode::Phone(result) = &model.mode else {
        return;
    };
    let chrome = &theme.chrome;
    let (ink, dim) = (chrome.label, chrome.secondary);
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let card = match result.as_ref() {
        Err(problem) => {
            let (title, explanation) = problem.instructions();
            let room = area.width.min(px(404.));
            let lines = model.metrics.wrap_lines(
                explanation,
                room,
                scale,
                ((area.height - px(36.)) / px(18.)).max(0) as usize,
                false,
            );
            let y = area.y + ((area.height - px(32.) - lines.len() as i32 * px(18.)) / 2).max(0);
            p.text(
                Rect {
                    y,
                    height: px(24.),
                    ..area
                },
                title,
                Style::Dialog,
                Align::Center,
                ink,
            );
            for (i, text) in lines.iter().enumerate() {
                p.text(
                    Rect {
                        y: y + px(32.) + i as i32 * px(18.),
                        height: px(18.),
                        ..area
                    },
                    text,
                    Style::Message,
                    Align::Center,
                    dim,
                );
            }
            return;
        }
        Ok(card) => card,
    };
    let layout = layout::PhoneLayout::fit(area, scale, card.code.side);
    let text = layout.details;
    let align = if layout.stacked {
        Align::Center
    } else {
        Align::Start
    };
    if let Some((square, unit)) = layout.qr {
        draw_code(p, &card.code, square, unit);
    }
    let title = if layout.qr.is_none() {
        "Use Copy code"
    } else if text.width < px(136.) {
        "On your phone"
    } else {
        "Scan with Moonship"
    };
    let sub = if layout.qr.is_none() {
        "Tap Paste on your phone, or make this window larger to see the QR code."
    } else if card.alternate().is_some() {
        "Tap Scan pairing code on your phone. Use the local network here and Tailscale when away."
    } else {
        "Open Moonship on your phone and tap Scan pairing code. Check the address, then sign in."
    };
    let network_top = layout.network.map_or(text.y + text.height, |r| r.y);
    let room = network_top - text.y;
    let mut y = text.y;
    if room >= px(42.) {
        let height = px(24.);
        let style = if text.width < px(210.) {
            Style::Heading
        } else {
            Style::Dialog
        };
        p.text(Rect { height, ..text }, title, style, align, ink);
        y += height;
    }
    if room >= px(90.) {
        y += px(4.);
        let short = if layout.qr.is_none() {
            "Tap Paste on your phone."
        } else if text.width < px(136.) {
            "Tap Scan pairing code."
        } else {
            "Tap Scan pairing code on your phone."
        };
        let body = if text.width < px(198.) || room < px(114.) {
            short
        } else {
            sub
        };
        let lines = model
            .metrics
            .wrap_lines(body, text.width - px(8.), scale, 3, false);
        for line in &lines {
            p.text(
                Rect {
                    y,
                    height: px(18.),
                    ..text
                },
                line,
                Style::Message,
                align,
                dim,
            );
            y += px(18.);
        }
    }
    let alt = card.alternate();
    if room >= px(138.) || (room >= px(70.) && room < px(90.)) {
        y = network_top - px(50.);
        let account = card.address();
        p.text(
            Rect {
                y,
                height: px(20.),
                ..text
            },
            if alt.is_some() { &account } else { &card.name },
            if alt.is_some() {
                Style::Code
            } else {
                Style::Heading
            },
            align,
            ink,
        );
    }
    if room >= px(20.) {
        let address = match alt {
            Some(other) if room >= px(138.) || (room >= px(70.) && room < px(90.)) => {
                format!("+ {other}")
            }
            Some(other) => format!("{} + {other}", card.address()),
            None => card.address(),
        };
        p.text(
            Rect {
                y: network_top - px(24.),
                height: px(19.),
                ..text
            },
            &address,
            Style::Code,
            align,
            dim,
        );
    }
    if let Some(r) = layout.network {
        let choices = layout.choices(card, scale);
        let accent = Palette::for_theme(theme).accent_text;
        p.fill(r, 9., chrome.group);
        if choices.len() < 2 {
            let caption = if choices.is_empty() {
                card.network(card.selected).to_owned()
            } else {
                format!(
                    "{}   {}/{}   ⇄",
                    card.network(card.selected),
                    card.selected + 1,
                    card.count()
                )
            };
            let active = choices.first().is_some_and(|&(action, _)| {
                model.hover == Some(action) || model.pressed == Some(action)
            });
            if active {
                p.fill(r, 9., chrome.focus);
            }
            p.text(
                r,
                &caption,
                Style::Message,
                Align::Center,
                if choices.is_empty() { ink } else { accent },
            );
        } else {
            for (index, (action, rect)) in choices.into_iter().enumerate() {
                let selected = index == card.selected;
                if selected || model.hover == Some(action) || model.pressed == Some(action) {
                    let inner = p.inset(rect, 2., 2.);
                    p.fill(inner, 7., if selected { chrome.focus } else { chrome.tile });
                }
                let title = card.network(index);
                p.text(
                    rect,
                    title,
                    if selected {
                        Style::Title
                    } else {
                        Style::Message
                    },
                    Align::Center,
                    if selected { accent } else { ink },
                );
            }
        }
    }
}
