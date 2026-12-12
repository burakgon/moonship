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

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8)
}

fn outlined(rect: Rect, edge: (f64, i32), scale: f64, stroke: Rgba, base: Rgb, fill: Option<Rgba>, out: &mut Vec<Mark<'_>>) {
    let (radius, border) = edge;
    out.push(card::filled(rect, radius, scale, stroke));
    let inner = Rect {
        x: rect.x + border,
        y: rect.y + border,
        width: (rect.width - 2 * border).max(0),
        height: (rect.height - 2 * border).max(0),
    };
    let inner_r = (radius - border as f64 / scale).max(0.0);
    out.push(card::filled(inner, inner_r, scale, tint(base, 255)));
    if let Some(fill) = fill {
        out.push(card::filled(inner, inner_r, scale, fill));
    }
}

fn platform_name() -> &'static str {
    if cfg!(target_os = "linux") { "Linux" } else { "macOS" }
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
        let busy = model.pending.is_some();
        let spin_step = model.pending.as_ref().map_or(0, |job| {
            ((job.started.elapsed().as_micros() / icons::STEP.as_micros()) % u128::from(icons::TURN)) as u8
        });

        // Backdrop scrim and card frame.
        out.push(fill(0, 0, size.0 as i32, size.1 as i32, 0.0, [0, 0, 0, if dark { 112 } else { 72 }]));
        card::frame(f, scale, theme, out);

        // Header icon, title, subtle live summary, and divider.
        let heading = match &model.mode {
            Mode::List => "Computers",
            Mode::Edit(e) if !e.saved => "Add computer",
            Mode::Edit(e) if e.connect_failed => "Connect computer",
            Mode::Edit(_) => "Edit route",
            Mode::ConfirmRemove { .. } => "Remove computer",
        };
        out.push(Mark::Icon {
            icon: Icon::Computers,
            x: left,
            y: f.y + (self.header_h - px(14.0)) / 2,
            color: tint(pal.accent_text, 255),
        });
        let heading_x = left + px(22.0);
        let heading_right = match &model.mode {
            Mode::List if !model.hosts.is_empty() => right - px(176.0),
            _ => right - px(36.0),
        };
        out.push(label(
            heading,
            Style::Heading,
            heading_x,
            f.y + self.header_h / 2 + px(5.0),
            (heading_right - heading_x).max(0),
            ink,
            Align::Start,
        ));
        if matches!(model.mode, Mode::List) && !model.hosts.is_empty() && f.width >= px(420.0) {
            let live_count = model.hosts.iter().filter(|h| matches!(h.state.as_str(), "online" | "incoming")).count();
            let summary = if live_count > 0 {
                format!("{live_count} connected")
            } else {
                format!("{} saved", model.hosts.len())
            };
            let pill_x = heading_x + px(84.0);
            let pill_w = px(82.0);
            if pill_x + pill_w < heading_right {
                let pill = Rect {
                    x: pill_x,
                    y: f.y + (self.header_h - px(20.0)) / 2,
                    width: pill_w,
                    height: px(20.0),
                };
                let (bg, fg) = if live_count > 0 {
                    (tint(pal.green, if dark { 32 } else { 24 }), pal.green_text)
                } else {
                    (chrome.tile, dim)
                };
                out.push(card::filled(pill, 10.0, scale, bg));
                out.push(label(&summary, Style::Caption, pill.x, pill.y + px(14.0), pill.width, fg, Align::Center));
            }
        }
        out.push(fill(f.x, f.y + self.header_h, f.width, one, 0.0, chrome.rule));

        // Optional inline feedback / error / pending progress banner.
        if let Some(banner) = &self.banner {
            let r = banner.rect;
            let (stroke, bg, fg) = match banner.tone {
                BannerTone::Error => (
                    tint(pal.danger, if dark { 120 } else { 96 }),
                    tint(pal.danger, if dark { 30 } else { 20 }),
                    pal.danger_text,
                ),
                BannerTone::Busy => (
                    tint(pal.accent, if dark { 116 } else { 90 }),
                    tint(pal.accent, if dark { 28 } else { 18 }),
                    pal.accent_text,
                ),
                BannerTone::Info => (
                    tint(pal.green, if dark { 110 } else { 90 }),
                    tint(pal.green, if dark { 26 } else { 18 }),
                    pal.green_text,
                ),
            };
            outlined(r, (8.0, one), scale, stroke, card_bg, Some(bg), out);
            let mut text_x = r.x + px(11.0);
            if banner.tone == BannerTone::Busy {
                out.push(Mark::Icon {
                    icon: Icon::Spinner(spin_step),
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

        // Schematic left node ("This computer") and SSH bus connectors.
        if let Some(local) = self.local {
            let mid = local.y + local.height / 2;
            let trunk_start = local.x + local.width;
            let bus_x = trunk_start + px(28.0);
            let stroke = px(1.5).max(1);

            let any_live = model.hosts.iter().any(|h| matches!(h.state.as_str(), "online" | "incoming"));
            let any_busy = model.hosts.iter().any(|h| matches!(h.state.as_str(), "connecting" | "retrying"));
            let trunk_color = if any_live {
                pal.green
            } else if any_busy {
                pal.amber
            } else {
                dim
            };

            if self.rows.is_empty() {
                // First-run dashed connector into the onboarding card.
                let target_x = self.empty_box.map_or(trunk_start + px(54.0), |r| r.x);
                let mut dx = trunk_start + px(4.0);
                while dx + px(4.0) < target_x - px(4.0) {
                    out.push(fill(dx, mid, px(5.0), stroke, 0.5, tint(pal.accent, 140)));
                    dx += px(9.0);
                }
                out.push(fill(target_x - px(3.0), mid - px(2.5), px(6.0), px(6.0), 3.0, tint(pal.accent, 200)));
            } else {
                // Draw inactive branches first, then active/connecting branches on top
                // so live green lines are never painted over by dim offline lines.
                for pass_live in [false, true] {
                    for (idx, row) in self.rows.iter().enumerate() {
                        let Some(host) = model.hosts.get(idx + self.first) else {
                            continue;
                        };
                        let state_kind = match host.state.as_str() {
                            "online" | "incoming" => 2,
                            "connecting" | "retrying" => 1,
                            _ => 0,
                        };
                        let is_live_pass = state_kind > 0;
                        if is_live_pass != pass_live {
                            continue;
                        }
                        let c = match state_kind {
                            2 => pal.green,
                            1 => pal.amber,
                            _ => dim,
                        };
                        let alpha_v = if is_live_pass { 185 } else { 115 };
                        let alpha_h = if is_live_pass { 205 } else { 125 };
                        let ry = row.y + row.height / 2;
                        out.push(fill(bus_x, mid.min(ry), stroke, (ry - mid).abs() + stroke, 0.5, tint(c, alpha_v)));
                        out.push(fill(bus_x, ry, (row.x - bus_x).max(0), stroke, 0.5, tint(c, alpha_h)));
                        // Junction dot at the branch corner.
                        out.push(fill(bus_x - px(2.0), ry - px(2.0), px(5.0), px(5.0), 2.5, tint(c, 255)));
                        // Terminal port dot at the host card's left edge.
                        out.push(fill(row.x - px(3.0), ry - px(2.5), px(6.0), px(6.0), 3.0, tint(c, 255)));
                    }
                }
                // Trunk from "This computer" into the SSH bus pill.
                out.push(fill(
                    trunk_start,
                    mid,
                    (bus_x - trunk_start).max(0),
                    stroke,
                    0.5,
                    tint(trunk_color, if any_live || any_busy { 210 } else { 145 }),
                ));
                // Clean opaque SSH pill centered on the bus junction so lines
                // break neatly behind the label.
                let pill_w = px(34.0);
                let pill_h = px(17.0);
                let pill = Rect {
                    x: bus_x - pill_w / 2,
                    y: mid - pill_h / 2,
                    width: pill_w,
                    height: pill_h,
                };
                outlined(
                    pill,
                    (8.5, one),
                    scale,
                    if any_live { tint(pal.green, 120) } else { chrome.rule },
                    card_bg,
                    Some(if any_live {
                        tint(pal.green, if dark { 24 } else { 18 })
                    } else {
                        chrome.tile
                    }),
                    out,
                );
                out.push(label(
                    "SSH",
                    Style::Caption,
                    pill.x,
                    pill.y + px(12.5),
                    pill.width,
                    if any_live { pal.green_text } else { dim },
                    Align::Center,
                ));
            }

            // "This computer" schematic node card.
            outlined(
                local,
                (12.0, one),
                scale,
                tint(pal.accent, if dark { 95 } else { 75 }),
                card_bg,
                Some(tint(pal.accent, if dark { 24 } else { 14 })),
                out,
            );
            // Status dot at top-right of local node.
            let local_dot = if any_live { pal.green } else { pal.accent };
            out.push(fill(
                local.x + local.width - px(14.0),
                local.y + px(9.0),
                px(6.0),
                px(6.0),
                3.0,
                tint(local_dot, 220),
            ));
            let middle = local.x + local.width / 2;
            // Minimal monitor illustration with command prompt.
            out.push(fill(
                middle - px(18.0),
                local.y + px(14.0),
                px(36.0),
                px(23.0),
                4.5,
                tint(pal.accent_text, 235),
            ));
            out.push(fill(middle - px(16.0), local.y + px(16.0), px(32.0), px(19.0), 2.5, tint(card_bg, 255)));
            out.push(label(
                ">_",
                Style::Code,
                local.x,
                local.y + px(29.0),
                local.width,
                pal.accent_text,
                Align::Center,
            ));
            out.push(fill(
                middle - px(2.5),
                local.y + px(37.0),
                px(5.0),
                px(3.5),
                0.0,
                tint(pal.accent_text, 235),
            ));
            out.push(fill(
                middle - px(10.0),
                local.y + px(40.5),
                px(20.0),
                px(2.0),
                1.0,
                tint(pal.accent_text, 235),
            ));
            out.push(label(
                "This computer",
                Style::Title,
                local.x + px(4.0),
                local.y + px(62.0),
                local.width - px(8.0),
                ink,
                Align::Center,
            ));
            out.push(label(
                platform_name(),
                Style::Note,
                local.x + px(4.0),
                local.y + px(79.0),
                local.width - px(8.0),
                dim,
                Align::Center,
            ));
        }

        // First-run / empty state onboarding card.
        if let Some(empty) = self.empty_box {
            outlined(empty, (11.0, one), scale, chrome.rule, card_bg, Some(chrome.group), out);
            let ex = empty.x + px(16.0);
            let ew = (empty.width - px(32.0)).max(0);
            out.push(label(
                "Connect another computer",
                Style::Heading,
                ex,
                empty.y + px(28.0),
                ew,
                ink,
                Align::Start,
            ));
            out.push(label(
                "Open Terminals and Agents on another Mac or Linux machine over SSH.",
                Style::Entry,
                ex,
                empty.y + px(50.0),
                ew,
                dim,
                Align::Start,
            ));
            if empty.height >= px(164.0) {
                let guide = Rect {
                    x: ex,
                    y: empty.y + px(62.0),
                    width: ew,
                    height: px(64.0),
                };
                outlined(guide, (8.0, one), scale, chrome.rule, chrome.window, None, out);
                let gx = guide.x + px(11.0);
                let gw = (guide.width - px(22.0)).max(0);
                out.push(label(
                    "1. Install Moonship on the remote computer and verify SSH key login.",
                    Style::Note,
                    gx,
                    guide.y + px(21.0),
                    gw,
                    ink,
                    Align::Start,
                ));
                out.push(label(
                    "2. Enter an SSH alias, hostname or IP address.",
                    Style::Note,
                    gx,
                    guide.y + px(39.0),
                    gw,
                    dim,
                    Align::Start,
                ));
                out.push(label(
                    "studio   ·   alice@10.0.0.12   ·   dev@box --port 2222",
                    Style::Code,
                    gx,
                    guide.y + px(55.0),
                    gw,
                    pal.accent_text,
                    Align::Start,
                ));
            } else {
                out.push(label(
                    "studio  ·  alice@10.0.0.12  ·  dev@box --port 2222",
                    Style::Code,
                    ex,
                    empty.y + px(74.0),
                    ew,
                    pal.accent_text,
                    Align::Start,
                ));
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
            out.push(label(
                &format!("Remove “{name}”?"),
                Style::Heading,
                left,
                title_y,
                right - left,
                ink,
                Align::Start,
            ));
            outlined(cbox, (8.0, one), scale, chrome.rule, chrome.window, None, out);
            out.push(label(
                name,
                Style::Title,
                cbox.x + px(12.0),
                cbox.y + px(19.0),
                cbox.width - px(24.0),
                ink,
                Align::Start,
            ));
            out.push(label(
                address,
                Style::Code,
                cbox.x + px(12.0),
                cbox.y + px(35.0),
                cbox.width - px(24.0),
                dim,
                Align::Start,
            ));
            let line1_y = cbox.y + cbox.height + px(if self.footer_h == 0 { 15. } else { 22. });
            out.push(label(
                if self.footer_h == 0 {
                    "Remote programs keep running."
                } else {
                    "Remove the saved SSH route from this computer."
                },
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
                    let selected = model.cursor == i;
                    let stroke = if selected {
                        tint(pal.accent, if dark { 195 } else { 170 })
                    } else {
                        chrome.rule
                    };
                    let fill_rgba = if selected {
                        tint(pal.accent, if dark { 24 } else { 15 })
                    } else if hot {
                        chrome.focus
                    } else {
                        chrome.tile
                    };
                    let border = if selected { px(1.0).max(1) } else { one };
                    outlined(r, (10.0, border), scale, stroke, card_bg, Some(fill_rgba), out);

                    let x = r.x + px(14.0);
                    let info_w = if self.stacked_rows {
                        (r.width - px(26.0)).max(0)
                    } else if h.state == "incoming" {
                        (r.width - px(124.0)).max(0)
                    } else {
                        (r.width - px(200.0)).max(0)
                    };

                    // Status dot or animated spinner.
                    if host_busy || matches!(h.state.as_str(), "connecting" | "retrying") {
                        out.push(Mark::Icon {
                            icon: Icon::Spinner(spin_step),
                            x: x - px(2.0),
                            y: r.y + px(12.0),
                            color: tint(pal.amber, 255),
                        });
                    } else {
                        if matches!(h.state.as_str(), "online" | "incoming") {
                            out.push(fill(
                                x - px(2.5),
                                r.y + px(13.5),
                                px(13.0),
                                px(13.0),
                                6.5,
                                tint(dot_color, if dark { 52 } else { 40 }),
                            ));
                        }
                        out.push(fill(x, r.y + px(16.0), px(8.0), px(8.0), 4.0, tint(dot_color, 255)));
                    }

                    let title_text = if h.state == "incoming" {
                        format!("SSH client {}", h.name)
                    } else {
                        h.name.clone()
                    };
                    out.push(label(
                        &title_text,
                        Style::Title,
                        x + px(16.0),
                        r.y + px(24.0),
                        (info_w - px(16.0)).max(0),
                        ink,
                        Align::Start,
                    ));
                    let route_shown = if h.state == "incoming" { &h.address } else { &h.route };
                    out.push(label(route_shown, Style::Code, x, r.y + px(42.0), info_w, dim, Align::Start));
                    let status = match h.state.as_str() {
                        "offline" if !h.detail.is_empty() => format!("Offline  ·  {}", clean_single_paragraph(&h.detail)),
                        "online" if !h.detail.is_empty() => format!("Online  ·  {}", h.detail),
                        "retrying" if !h.detail.is_empty() => format!("Reconnecting  ·  {}", clean_single_paragraph(&h.detail)),
                        "incoming" => "Incoming SSH connection".into(),
                        "online" => "Online".into(),
                        "retrying" => "Reconnecting…".into(),
                        "connecting" => "Connecting…".into(),
                        _ => "Offline".into(),
                    };
                    out.push(label(&status, Style::Caption, x, r.y + px(58.0), info_w, status_color, Align::Start));
                }
                Action::Name | Action::Address => {
                    let Mode::Edit(e) = &model.mode else {
                        continue;
                    };
                    let is_route = action == Action::Address;
                    let locked = !is_route && e.saved;
                    let active = !busy && !locked && ((e.focus == FieldKind::Route) == is_route);
                    let field = if is_route { &e.route } else { &e.name };

                    // Field label and subtle right-side context hint.
                    let field_title = if is_route { "SSH address or alias" } else { "Name" };
                    out.push(label(field_title, Style::Title, r.x, r.y - px(6.0), r.width / 2, ink, Align::Start));
                    if locked {
                        let badge_w = px(82.0);
                        let badge = Rect {
                            x: r.x + r.width - badge_w,
                            y: r.y - px(20.0),
                            width: badge_w,
                            height: px(16.0),
                        };
                        out.push(card::filled(badge, 8.0, scale, tint(pal.green, if dark { 32 } else { 22 })));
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
                        out.push(label(hint, Style::Note, r.x + r.width / 2, r.y - px(6.0), r.width / 2, dim, Align::End));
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

                    let pad = px(10.0);
                    let text_x = r.x + pad;
                    let text_room = (r.width - 2 * pad).max(1);
                    let text_y = r.y + r.height / 2 + px(4.5);
                    let caret_h = px(17.0);
                    let caret_y = r.y + (r.height - caret_h) / 2;

                    let (display, display_cursor) = if active {
                        display_with_composing(&field.value, field.cursor, &e.composing, e.composing_cursor)
                    } else {
                        (field.value.clone(), field.cursor)
                    };

                    if display.is_empty() {
                        let placeholder = if is_route { "alice@studio.local  or  studio-alias" } else { "studio" };
                        out.push(label(placeholder, Style::Entry, text_x, text_y, text_room, dim, Align::Start));
                        if active {
                            out.push(fill(text_x, caret_y, px(1.5).max(1), caret_h, 0.5, tint(theme.cursor, 255)));
                        }
                    } else {
                        let vp = field_viewport(&model.metrics, &display, display_cursor, text_room, scale);
                        let visible = &display[vp.start..vp.end];

                        // Selection highlight behind text.
                        if active
                            && e.composing.is_empty()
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
                        if active && !e.composing.is_empty() {
                            let comp_start = clamp_char_boundary(&field.value, field.cursor).clamp(vp.start, vp.end);
                            let comp_end = (comp_start + e.composing.len()).clamp(vp.start, vp.end);
                            if comp_end > comp_start {
                                let ux0 = text_x + model.metrics.width_px(&display[vp.start..comp_start], scale, false);
                                let ux1 = text_x + model.metrics.width_px(&display[vp.start..comp_end], scale, false);
                                out.push(fill(
                                    ux0,
                                    text_y + px(2.5),
                                    (ux1 - ux0).max(0),
                                    px(1.0).max(1),
                                    0.0,
                                    tint(pal.accent, 220),
                                ));
                            }
                        }

                        out.push(label(
                            visible,
                            Style::Entry,
                            text_x,
                            text_y,
                            text_room,
                            if locked { dim } else { ink },
                            Align::Start,
                        ));

                        // Crisp drawn caret bar (when focused and no non-empty selection).
                        if active && (field.selection().is_none() || !e.composing.is_empty()) {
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
                        x: r.x + (r.width - px(14.0)) / 2,
                        y: r.y + (r.height - px(14.0)) / 2,
                        color: tint(if hot { ink } else { dim }, 255),
                    });
                }
                Action::Add
                | Action::Save
                | Action::Cancel
                | Action::ConfirmRemove
                | Action::Open(_)
                | Action::Edit(_)
                | Action::Remove(_)
                | Action::Toggle(_) => {
                    let (title, style) = match action {
                        Action::Add => ("+ Add computer", ButtonStyle::Primary),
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
                                _ => "Cancel",
                            };
                            (text, ButtonStyle::Secondary)
                        }
                        Action::ConfirmRemove => (if busy { "Removing…" } else { "Remove" }, ButtonStyle::DangerPrimary),
                        Action::Open(_) => ("Open", ButtonStyle::AccentTint),
                        Action::Edit(_) => ("Edit", ButtonStyle::Secondary),
                        Action::Remove(_) => ("Remove", ButtonStyle::DangerSubtle),
                        Action::Toggle(i) => {
                            let offline = model.hosts.get(i).is_some_and(|h| h.state == "offline");
                            (if offline { "Connect" } else { "Disconnect" }, ButtonStyle::Secondary)
                        }
                        _ => unreachable!(),
                    };

                    let radius = 7.0;
                    let text_color = match style {
                        ButtonStyle::Primary => {
                            let base = if down {
                                mix_rgb(pal.accent, [0, 0, 0], 0.16)
                            } else if hot {
                                mix_rgb(pal.accent, if dark { [255, 255, 255] } else { [0, 0, 0] }, 0.10)
                            } else {
                                pal.accent
                            };
                            out.push(card::filled(r, radius, scale, tint(base, if busy { 135 } else { 255 })));
                            [255, 255, 255]
                        }
                        ButtonStyle::DangerPrimary => {
                            let base = if down {
                                mix_rgb(pal.danger, [0, 0, 0], 0.16)
                            } else if hot {
                                mix_rgb(pal.danger, if dark { [255, 255, 255] } else { [0, 0, 0] }, 0.10)
                            } else {
                                pal.danger
                            };
                            out.push(card::filled(r, radius, scale, tint(base, if busy { 135 } else { 255 })));
                            [255, 255, 255]
                        }
                        ButtonStyle::AccentTint => {
                            let stroke = tint(pal.accent, if hot || down { 150 } else { 90 });
                            let bg = tint(
                                pal.accent,
                                if down {
                                    72
                                } else if hot {
                                    48
                                } else if dark {
                                    30
                                } else {
                                    20
                                },
                            );
                            outlined(r, (radius, one), scale, stroke, card_bg, Some(bg), out);
                            if busy { dim } else { pal.accent_text }
                        }
                        ButtonStyle::Secondary => {
                            let stroke = if hot || down {
                                tint(ink, if dark { 64 } else { 54 })
                            } else {
                                chrome.rule
                            };
                            let bg = if down {
                                tint(ink, if dark { 42 } else { 32 })
                            } else if hot {
                                chrome.focus
                            } else {
                                chrome.tile
                            };
                            outlined(r, (radius, one), scale, stroke, card_bg, Some(bg), out);
                            if busy { dim } else { ink }
                        }
                        ButtonStyle::DangerSubtle => {
                            let stroke = if hot || down { tint(pal.danger, 145) } else { chrome.rule };
                            let bg = if down {
                                tint(pal.danger, 64)
                            } else if hot {
                                tint(pal.danger, if dark { 36 } else { 24 })
                            } else {
                                chrome.tile
                            };
                            outlined(r, (radius, one), scale, stroke, card_bg, Some(bg), out);
                            if busy { dim } else { pal.danger_text }
                        }
                    };

                    let font_style = if r.height <= px(24.0) { Style::Note } else { Style::Entry };
                    let text_base = r.y + r.height / 2 + px(if r.height <= px(24.0) { 4.2 } else { 4.8 });
                    out.push(label(
                        title,
                        font_style,
                        r.x + px(4.0),
                        text_base,
                        (r.width - px(8.0)).max(0),
                        text_color,
                        Align::Center,
                    ));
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

        let footer_hint = match &model.mode {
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
            Mode::Edit(_) => format!("{ret} Save    Esc Cancel"),
            Mode::ConfirmRemove { .. } => format!("{ret} Remove    Esc Cancel"),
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
