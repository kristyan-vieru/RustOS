use std::cmp::Ordering;
use std::collections::VecDeque;

use egui::{
    Align, Align2, Area, Button, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, RichText,
    Sense, Stroke, TopBottomPanel, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use egui_plot::{HLine, Line, Plot, PlotPoints};

use crate::state::{default_dir, filter_and_sort, ProcessesState, SortDir, SortKey, Toast};
use crate::telemetry::{self, PollInterval, SystemSnapshot};
use rustos_theme::{
    ACCENT, ACCENT_HOVER, BORDER, CANVAS, CARD, SYNTAX_KEYWORD, SYNTAX_STRING, TEXT, TEXT_MUTED,
};

const _: () = ();

fn health_color(pct: f64, normal: Color32) -> Color32 {
    if pct >= 90.0 {
        SYNTAX_KEYWORD
    } else if pct >= 75.0 {
        ACCENT_HOVER
    } else {
        normal
    }
}

fn numeric(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .font(egui::FontId::new(13.0, egui::FontFamily::Monospace))
        .color(TEXT)
}

fn card_frame() -> Frame {
    Frame::default()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

pub fn draw_toast(ctx: &egui::Context, toast: &Toast) {
    Area::new(Id::new("pulsewin-toast"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
        .show(ctx, |ui| {
            Frame::default()
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, toast.color()))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.label(RichText::new(&toast.message).color(TEXT));
                });
        });
}

fn badge(ui: &mut Ui, text: String) {
    Frame::default()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(numeric(text).color(TEXT_MUTED));
        });
}

const ACCENT_CPU: Color32 = Color32::from_rgb(59, 130, 246);
const ACCENT_MEM: Color32 = Color32::from_rgb(16, 185, 129);

pub fn draw_header(
    ui: &mut Ui,
    view_title: &str,
    snapshot: &SystemSnapshot,
    poll: &mut PollInterval,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(view_title).size(20.0).strong().color(TEXT));
        ui.add_space(8.0);
        badge(ui, format!("Processes: {}", snapshot.processes.len()));
        badge(
            ui,
            format!("Uptime: {}", telemetry::format_uptime(snapshot.uptime_secs)),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for opt in [
                PollInterval::Paused,
                PollInterval::TwoSec,
                PollInterval::OneSec,
                PollInterval::HalfSec,
            ] {
                if ui.selectable_label(*poll == opt, opt.label()).clicked() {
                    *poll = opt;
                }
            }
            ui.label(RichText::new("Refresh").color(TEXT_MUTED).size(12.0));
        });
    });
}

fn health_bar(ui: &mut Ui, pct: f64, color: Color32) {
    let height = 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let frac = (pct / 100.0).clamp(0.0, 1.0) as f32;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), BORDER);
    if frac > 0.0 {
        let mut filled = rect;
        filled.set_width(rect.width() * frac);
        painter.rect_filled(filled, CornerRadius::same(3), color);
    }
}

fn chart(ui: &mut Ui, id: &str, title: &str, accent: Color32, history: &VecDeque<[f64; 2]>) {
    let points: PlotPoints = history.iter().copied().collect();
    Plot::new(id)
        .height(110.0)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_drag(false)
        .allow_double_click_reset(false)
        .show_axes(egui::Vec2b::new(false, true))
        .show_x(false)
        .set_margin_fraction(Vec2::new(0.0, 0.02))
        .include_y(0.0)
        .include_y(100.0)
        .label_formatter(move |name, value| {
            let y = history
                .iter()
                .copied()
                .min_by(|a, b| {
                    (value.x - a[0]).abs().partial_cmp(&(value.x - b[0]).abs()).unwrap_or(Ordering::Equal)
                })
                .map(|pair| pair[1])
                .unwrap_or(value.y);
            if name.is_empty() {
                format!("{:.1}%", y)
            } else {
                format!("{name}: {:.1}%", y)
            }
        })
        .show(ui, |plot_ui| {
            plot_ui.line(
                Line::new(points)
                    .name(title.to_owned())
                    .color(accent)
                    .width(2.0_f32)
                    .fill(0.0_f32)
                    .fill_alpha(0.18_f32),
            );
            // Faint horizontal grid lines at 25 / 50 / 75 %.
            let grid = BORDER.linear_multiply(0.45);
            for y in [25.0, 50.0, 75.0] {
                plot_ui.hline(HLine::new(y).stroke(egui::Stroke::new(1.0_f32, grid)));
            }
        });
}

struct MetricCard<'a> {
    title: &'a str,
    accent: Color32,
    pct: f64,
    detail: String,
    history: &'a VecDeque<[f64; 2]>,
    plot_id: &'a str,
}

fn metric_card<F>(ui: &mut Ui, card: MetricCard<'_>, extra: F)
where
    F: FnOnce(&mut Ui),
{
    let MetricCard {
        title,
        accent,
        pct,
        detail,
        history,
        plot_id,
    } = card;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let color = health_color(pct, accent);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).color(TEXT_MUTED).size(13.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(numeric(format!("{:.1}%", pct)).color(color));
            });
        });
        ui.add_space(2.0);
        ui.label(numeric(detail).color(TEXT_MUTED));
        ui.add_space(6.0);
        health_bar(ui, pct, color);
        ui.add_space(8.0);
        chart(ui, plot_id, title, accent, history);
        extra(ui);
    });
}

fn per_core_strip(ui: &mut Ui, per_core: &[f32]) {
    if per_core.is_empty() {
        return;
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Per-core").color(TEXT_MUTED).size(12.0));
    ui.add_space(4.0);
    let n = per_core.len();
    let spacing = ui.spacing().item_spacing.x;
    let total_w = ui.available_width();
    let bar_w = ((total_w - spacing * (n.saturating_sub(1) as f32)) / n as f32).max(4.0);
    ui.horizontal(|ui| {
        for (i, cpu) in per_core.iter().enumerate() {
            let pct = *cpu as f64;
            let color = health_color(pct, ACCENT_CPU);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(bar_w, 18.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(3), BORDER);
            let h = rect.height() * (pct / 100.0).clamp(0.0, 1.0) as f32;
            if h > 0.0 {
                let mut filled = rect;
                filled.min.y = rect.max.y - h;
                painter.rect_filled(filled, CornerRadius::same(3), color);
            }
            resp.on_hover_text(format!("Core {i}: {pct:.1}%"));
        }
    });
}

pub fn draw_dashboard(ui: &mut Ui, snapshot: &SystemSnapshot) {
    let cpu_pct = snapshot.global_cpu_percent as f64;
    let mem_pct = if snapshot.total_ram_gb > 0.0 {
        snapshot.used_ram_gb * 100.0 / snapshot.total_ram_gb
    } else {
        0.0
    };

    ui.columns(2, |cols| {
        metric_card(
            &mut cols[0],
            MetricCard {
                title: "CPU Usage",
                accent: ACCENT_CPU,
                pct: cpu_pct,
                detail: format!("{} logical cores", snapshot.per_core_cpu_percent.len()),
                history: &snapshot.cpu_history,
                plot_id: "pulsewin-cpu-chart",
            },
            |ui| per_core_strip(ui, &snapshot.per_core_cpu_percent),
        );
        metric_card(
            &mut cols[1],
            MetricCard {
                title: "Memory Usage",
                accent: ACCENT_MEM,
                pct: mem_pct,
                detail: format!(
                    "{:.1} / {:.1} GB  ·  Swap {:.1} / {:.1} GB",
                    snapshot.used_ram_gb,
                    snapshot.total_ram_gb,
                    snapshot.used_swap_gb,
                    snapshot.total_swap_gb
                ),
                history: &snapshot.mem_history,
                plot_id: "pulsewin-mem-chart",
            },
            |_ui| {},
        );
    });
}

fn right_aligned(ui: &mut Ui, text: RichText) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(text);
    });
}

fn action_bar(
    ui: &mut Ui,
    state: &mut ProcessesState,
    row: telemetry::ProcessRow,
    snapshot: &SystemSnapshot,
    ctx: &egui::Context,
) {
    let own_pid = sysinfo::get_current_pid().map(|p| p.as_u32()).ok();
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&row.name).strong().color(TEXT));
            ui.label(RichText::new(format!("(PID {})", row.pid)).color(TEXT_MUTED));
            ui.label(
                numeric(format!(
                    "CPU {:.1}% · {:.0} MB",
                    row.cpu_percent, row.memory_mb
                ))
                .color(TEXT_MUTED),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Copy PID").clicked() {
                    state.copy_selected_pid(ctx);
                }

                let is_own = own_pid == Some(row.pid);
                let is_system = row.pid == 0 || row.pid == 4;
                if is_own {
                    ui.label(RichText::new("This is Pulse itself").color(TEXT_MUTED));
                } else if is_system {
                    ui.label(
                        RichText::new("System process — Windows protects it").color(TEXT_MUTED),
                    );
                } else if state.confirm_end {
                    if ui.button("Cancel").clicked() {
                        state.confirm_end = false;
                    }
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Confirm")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(SYNTAX_KEYWORD),
                        )
                        .clicked()
                    {
                        state.end_selected(snapshot);
                        state.selected = None;
                        state.confirm_end = false;
                    }
                    ui.label(
                        RichText::new("Confirm End Task?")
                            .strong()
                            .color(SYNTAX_KEYWORD),
                    );
                } else if ui
                    .add(
                        Button::new(
                            RichText::new("End Task")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(SYNTAX_KEYWORD),
                    )
                    .clicked()
                {
                    state.confirm_end = true;
                }
            });
        });
    });
}

fn human_rate(bytes: f64) -> String {
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut value = bytes.max(0.0);
    let mut index = 0usize;
    while value >= 1024.0 && index < UNITS.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    if index == 0 {
        format!("{:.0} {}", value, UNITS[index])
    } else {
        format!("{:.1} {}", value, UNITS[index])
    }
}

fn disk_row(ui: &mut Ui, disk: &crate::telemetry::DiskRow) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&disk.name).strong().color(TEXT));
            ui.label(
                egui::RichText::new(&disk.mount)
                    .color(TEXT_MUTED)
                    .size(11.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    numeric(format!("{:.1} / {:.1} GB", disk.used_gb, disk.total_gb))
                        .color(TEXT_MUTED),
                );
            });
        });
        ui.add_space(4.0);
        health_bar(ui, disk.percent, health_color(disk.percent, ACCENT_MEM));
        ui.add_space(2.0);
        ui.label(
            numeric(format!(
                "{:.1} GB free  ·  {:.1}% used",
                disk.free_gb, disk.percent
            ))
            .color(TEXT_MUTED)
            .size(11.0),
        );
    });
}

pub fn draw_disk(ui: &mut Ui, snapshot: &SystemSnapshot) {
    ui.label(
        egui::RichText::new("Disk Usage")
            .size(20.0)
            .strong()
            .color(TEXT),
    );
    ui.label(
        egui::RichText::new("Mounted volumes and free space")
            .color(TEXT_MUTED)
            .size(12.0),
    );
    ui.add_space(10.0);
    let total_used: f64 = snapshot.disks.iter().map(|disk| disk.used_gb).sum();
    let total_free: f64 = snapshot.disks.iter().map(|disk| disk.free_gb).sum();
    let total_size: f64 = snapshot.disks.iter().map(|disk| disk.total_gb).sum();
    ui.horizontal(|ui| {
        badge(ui, format!("Volumes: {}", snapshot.disks.len()));
        badge(ui, format!("Used: {:.1} GB", total_used));
        badge(ui, format!("Free: {:.1} GB", total_free));
        if total_size > 0.0 {
            badge(ui, format!("Util: {:.1}%", total_used / total_size * 100.0));
        }
    });
    ui.add_space(10.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for disk in &snapshot.disks {
                disk_row(ui, disk);
                ui.add_space(8.0);
            }
        });
}

pub fn draw_network(ui: &mut Ui, snapshot: &SystemSnapshot) {
    ui.label(
        egui::RichText::new("Network")
            .size(20.0)
            .strong()
            .color(TEXT),
    );
    ui.label(
        egui::RichText::new("Interface throughput since the last sample")
            .color(TEXT_MUTED)
            .size(12.0),
    );
    ui.add_space(10.0);
    ui.columns(2, |cols| {
        let network_card =
            |ui: &mut egui::Ui, title: &str, accent: Color32, rate: f64, total: u64| {
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).color(TEXT_MUTED).size(13.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(numeric(human_rate(rate)).color(accent));
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        numeric(format!("Total: {}", total))
                            .color(TEXT_MUTED)
                            .size(11.0),
                    );
                    ui.add_space(6.0);
                    health_bar(ui, 0.0, accent);
                });
            };
        network_card(
            &mut cols[0],
            "Download",
            ACCENT_MEM,
            snapshot.network_rx_bps,
            snapshot.network_rx_total,
        );
        network_card(
            &mut cols[1],
            "Upload",
            ACCENT_CPU,
            snapshot.network_tx_bps,
            snapshot.network_tx_total,
        );
    });
}

pub fn draw_processes(
    ui: &mut Ui,
    state: &mut ProcessesState,
    snapshot: &SystemSnapshot,
    ctx: &egui::Context,
) {
    state.handle_globals(ctx);
    if ctx.input(|i| i.key_pressed(Key::Escape)) && !state.search.is_empty() {
        state.search.clear();
        state.confirm_end = false;
    }

    state.tick(snapshot);
    state.clear_toast_if_expired();

    if let Some(t) = &state.toast {
        if !t.is_expired() {
            ctx.request_repaint_after(t.remaining());
            draw_toast(ctx, t);
        }
    }

    let view = filter_and_sort(
        &snapshot.processes,
        &state.search,
        state.hide_idle,
        state.sort_key,
        state.sort_dir,
    );

    let selected_row: Option<telemetry::ProcessRow> = state
        .selected
        .and_then(|pid| snapshot.processes.iter().find(|p| p.pid == pid).cloned());

    if let Some(row) = selected_row.clone() {
        TopBottomPanel::bottom("pulsewin-actionbar")
            .resizable(false)
            .frame(Frame::default().fill(CANVAS))
            .show_inside(ui, |ui| {
                ui.add_space(8.0);
                action_bar(ui, state, row, snapshot, ctx);
            });
    }

    ui.horizontal(|ui| {
        let resp = egui::Frame::new()
            .fill(CARD)
            .stroke(egui::Stroke::new(1.0_f32, BORDER))
            .corner_radius(egui::CornerRadius::same(6))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .hint_text("Search by name or PID…  (Ctrl+F)")
                        .desired_width(320.0)
                        .clip_text(true),
                )
            })
            .inner;
        state.search_id = Some(resp.id);
        ui.checkbox(
            &mut state.hide_idle,
            "Hide system idle / zero-CPU processes",
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                numeric(format!(
                    "{} of {} processes",
                    view.len(),
                    snapshot.processes.len()
                ))
                .color(TEXT_MUTED),
            );
        });
    });
    ui.add_space(8.0);

    if view.is_empty() {
        ui.label(RichText::new("No processes match your search.").color(TEXT_MUTED));
        return;
    }

    let selected_before = state.selected;
    let mut clicked: Option<u32> = None;

    let avail_height = ui.available_height();
    let builder = TableBuilder::new(ui)
        .id_salt("pulsewin-processes")
        .striped(false)
        .resizable(true)
        .cell_layout(Layout::left_to_right(Align::Center))
        .sense(Sense::click())
        .max_scroll_height(avail_height)
        .column(Column::auto().at_least(240.0).clip(true).resizable(true))
        .column(Column::auto().at_least(72.0).resizable(true))
        .column(Column::auto().at_least(92.0).resizable(true))
        .column(Column::auto().at_least(118.0).resizable(true))
        .column(Column::auto().at_least(180.0).resizable(true))
        .column(Column::auto().at_least(140.0).resizable(true));

    builder
        .header(24.0, |mut header| {
            header.col(|ui| header_cell(ui, "Name", SortKey::Name, state));
            header.col(|ui| header_cell(ui, "PID", SortKey::Pid, state));
            header.col(|ui| header_cell(ui, "CPU %", SortKey::Cpu, state));
            header.col(|ui| header_cell(ui, "Memory (MB)", SortKey::Memory, state));
            header.col(|ui| header_cell(ui, "Disk I/O", SortKey::Disk, state));
            header.col(|ui| header_cell(ui, "Status", SortKey::Status, state));
        })
        .body(|body| {
            let view_ref = &view;
            let clicked_ref = &mut clicked;
            body.rows(28.0, view_ref.len(), |mut row| {
                let idx = row.index();
                let Some(proc_row) = view_ref.get(idx).copied() else {
                    return;
                };
                row.set_selected(selected_before == Some(proc_row.pid));

                row.col(|ui| {
                    let parent = proc_row
                        .parent_pid
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "—".to_string());
                    ui.label(RichText::new(&proc_row.name).color(TEXT))
                        .on_hover_text(format!(
                            "PID {} · Parent {} · {}",
                            proc_row.pid, parent, proc_row.status
                        ));
                });
                row.col(|ui| {
                    right_aligned(ui, numeric(proc_row.pid.to_string()));
                });
                row.col(|ui| {
                    right_aligned(ui, numeric(format!("{:.1}", proc_row.cpu_percent)));
                });
                row.col(|ui| {
                    right_aligned(ui, numeric(format!("{:.0}", proc_row.memory_mb)));
                });
                row.col(|ui| {
                    right_aligned(
                        ui,
                        numeric(format!(
                            "R {:.0} · W {:.0} KB/s",
                            proc_row.disk_read_kb_s, proc_row.disk_write_kb_s
                        )),
                    );
                });
                row.col(|ui| {
                    let color = if proc_row.status.eq_ignore_ascii_case("running") {
                        SYNTAX_STRING
                    } else {
                        TEXT_MUTED
                    };
                    ui.label(
                        egui::RichText::new(&proc_row.status)
                            .color(color)
                            .size(11.0),
                    );
                });

                if row.response().clicked() {
                    *clicked_ref = Some(proc_row.pid);
                }
            });
        });

    if let Some(pid) = clicked {
        state.selected = Some(pid);
        state.confirm_end = false;
    }
}

fn header_cell(ui: &mut Ui, label: &str, key: SortKey, state: &mut ProcessesState) {
    let active = state.sort_key == key;
    let color = if active { ACCENT } else { TEXT };
    let mut text = RichText::new(label).color(color);
    if active {
        text = text.strong();
    }
    let resp = ui.add(
        egui::Button::new(text)
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(0.0_f32, egui::Color32::TRANSPARENT)),
    );
    ui.add_space(8.0);
    if resp.clicked() {
        if state.sort_key == key {
            state.sort_dir = match state.sort_dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        } else {
            state.sort_key = key;
            state.sort_dir = default_dir(key);
        }
    }
    if active {
        let center = egui::Pos2::new(resp.rect.max.x + 8.0, resp.rect.center().y);
        rustos_theme::sort_chevron(
            ui.painter(),
            center,
            10.0,
            state.sort_dir == SortDir::Asc,
            color,
        );
    }
}
