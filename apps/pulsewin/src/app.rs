use std::sync::{Arc, RwLock};
use std::time::Duration;

use crate::telemetry::{PollInterval, SystemSnapshot, TelemetryControl};
use eframe::egui;

use crate::state::ProcessesState;
use crate::ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Dashboard,
    Processes,
    Disk,
    Network,
}

pub struct PulseWinApp {
    snapshot: Arc<RwLock<SystemSnapshot>>,
    control: Arc<TelemetryControl>,
    poll: PollInterval,
    processes: ProcessesState,
    view: View,
    toasts: rustos_theme::Toasts,
}

impl PulseWinApp {
    pub fn new(_cc: &eframe::CreationContext) -> Self {
        let snapshot = Arc::new(RwLock::new(SystemSnapshot::default()));
        let control = Arc::new(TelemetryControl::new());
        crate::telemetry::spawn_telemetry(snapshot.clone(), control.clone());
        Self {
            snapshot,
            control,
            poll: PollInterval::OneSec,
            processes: ProcessesState::default(),
            view: View::Dashboard,
            toasts: rustos_theme::Toasts::default(),
        }
    }
}

impl eframe::App for PulseWinApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let inp = ctx.input(|i| i.clone());
        let mods = inp.modifiers;
        let ctrl = mods.ctrl || mods.command;

        if ctrl && inp.key_pressed(egui::Key::Num1) {
            self.view = View::Dashboard;
        }
        if ctrl && inp.key_pressed(egui::Key::Num2) {
            self.view = View::Processes;
        }
        if ctrl && inp.key_pressed(egui::Key::Num3) {
            self.view = View::Disk;
        }
        if ctrl && inp.key_pressed(egui::Key::Num4) {
            self.view = View::Network;
        }
        if inp.key_pressed(egui::Key::F5) {
            self.poll = PollInterval::OneSec;
            self.control.set(self.poll);
            ctx.request_repaint();
        }
        if inp.key_pressed(egui::Key::Space) {
            self.poll = if self.poll == PollInterval::Paused {
                PollInterval::OneSec
            } else {
                PollInterval::Paused
            };
            self.control.set(self.poll);
        }

        let snapshot = match self.snapshot.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };

        let view_title = match self.view {
            View::Dashboard => "Dashboard",
            View::Processes => "Processes",
            View::Disk => "Disk",
            View::Network => "Network",
        };

        egui::SidePanel::left("pulsewin-nav")
            .default_width(190.0)
            .min_width(160.0)
            .frame(
                egui::Frame::new()
                    .fill(rustos_theme::CARD)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                let mark_center = ui.cursor().min + egui::Vec2::new(9.0, 10.0);
                rustos_theme::paint_pulse_mark(ui.painter(), mark_center, 18.0);
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Pulse")
                        .size(18.0)
                        .strong()
                        .color(rustos_theme::TEXT),
                );
                ui.label(
                    egui::RichText::new("System Monitor")
                        .color(rustos_theme::TEXT_MUTED)
                        .size(11.0),
                );
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                let items = [
                    (View::Dashboard, "Dashboard", "Ctrl+1"),
                    (View::Processes, "Processes", "Ctrl+2"),
                    (View::Disk, "Disk", "Ctrl+3"),
                    (View::Network, "Network", "Ctrl+4"),
                ];
                for (view, label, shortcut) in items {
                    let active = self.view == view;
                    if ui
                        .selectable_label(
                            active,
                            egui::RichText::new(format!("{label}\n{shortcut}")).color(if active {
                                rustos_theme::TEXT
                            } else {
                                rustos_theme::TEXT_MUTED
                            }),
                        )
                        .clicked()
                    {
                        self.view = view;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("F5 refresh\nSpace pause")
                        .color(rustos_theme::TEXT_MUTED)
                        .size(10.0),
                );
            });

        egui::TopBottomPanel::top("pulsewin-header")
            .frame(
                egui::Frame::new()
                    .fill(rustos_theme::CANVAS)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                ui::draw_header(ui, view_title, &snapshot, &mut self.poll);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(rustos_theme::CANVAS)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| match self.view {
                View::Dashboard => {
                    ui::draw_dashboard(ui, &snapshot);
                    ui.add_space(12.0);
                    ui::draw_processes(ui, &mut self.processes, &snapshot, ctx);
                }
                View::Processes => {
                    ui::draw_processes(ui, &mut self.processes, &snapshot, ctx);
                }
                View::Disk => ui::draw_disk(ui, &snapshot),
                View::Network => ui::draw_network(ui, &snapshot),
            });

        self.control.set(self.poll);
        self.toasts.draw(ctx);

        if let Some(d) = self.poll.duration() {
            ctx.request_repaint_after(d.min(Duration::from_millis(100)));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.control.request_shutdown();
    }
}
