use gloo_timers::callback::Timeout;
use jimmkarri_core::{EngineState, EngineStatus};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::bridge;
use crate::icons::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Create,
    Design,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Voices,
    History,
}

struct Voice {
    initials: &'static str,
    name: &'static str,
    meta: &'static str,
}

const VOICES: [Voice; 2] = [
    Voice {
        initials: "VE",
        name: "Voz de ejemplo",
        meta: "es · 10 s",
    },
    Voice {
        initials: "NA",
        name: "Narrador",
        meta: "es · 8 s",
    },
];

const HISTORY: [(&str, &str, &str, &str); 3] = [
    (
        "09/12 21:35",
        "Prueba del historial en el panel lateral",
        "Voz de ejemplo",
        "3.7 s",
    ),
    (
        "09/12 21:21",
        "Hola, esta es una prueba de clonación",
        "Voz de ejemplo",
        "5.4 s",
    ),
    (
        "09/12 20:59",
        "Esta es una voz diseñada por el modelo",
        "Diseñada",
        "2.3 s",
    ),
];

const LANGS: [(&str, &str); 7] = [
    ("auto", "Auto"),
    ("es", "Español"),
    ("en", "English"),
    ("pt", "Português"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("zh", "中文"),
];

const PRESETS: [(&str, &str); 6] = [
    ("Aleatoria", ""),
    ("Mujer joven", "female, young adult"),
    ("Hombre joven", "male, young adult"),
    ("Mujer adulta, tono grave", "female, middle-aged, low pitch"),
    ("Hombre adulto, tono grave", "male, middle-aged, low pitch"),
    ("Susurro de mujer", "female, whisper"),
];

const TAGS: [(&str, &str); 6] = [
    ("", "Insertar etiqueta"),
    ("[laughter]", "[laughter]"),
    ("[sigh]", "[sigh]"),
    ("[question-en]", "[question-en]"),
    ("[surprise-oh]", "[surprise-oh]"),
    ("[dissatisfaction-hnn]", "[dissatisfaction-hnn]"),
];

fn split_segments(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        let len = current.chars().count();
        if matches!(ch, '.' | '!' | '?' | '\n') && len >= 55 {
            out.push(current.trim().to_string());
            current.clear();
        } else if len >= 140 {
            if let Some(pos) = current.rfind(' ') {
                let rest = current.split_off(pos + 1);
                out.push(current.trim().to_string());
                current = rest;
            }
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn eta_seconds(text: &str, steps: f64) -> Option<f64> {
    let chars = text.trim().chars().count() as f64;
    if chars == 0.0 {
        None
    } else {
        Some((chars / 14.0 * (steps / 32.0) + 0.8).max(1.0))
    }
}

#[component]
pub fn App() -> impl IntoView {
    let view = RwSignal::new(View::Create);
    let side_tab = RwSignal::new(SideTab::Voices);
    let selected_voice = RwSignal::new(0usize);
    let settings_open = RwSignal::new(false);
    let params_open = RwSignal::new(false);
    let status = RwSignal::new(EngineStatus::mock_ready());

    let text = RwSignal::new(String::new());
    let design_text = RwSignal::new(String::new());
    let language = RwSignal::new("auto".to_string());
    let tag = RwSignal::new("".to_string());
    let speed = RwSignal::new(1.0f64);
    let steps = RwSignal::new(32.0f64);
    let guidance = RwSignal::new(2.0f64);
    let generated = RwSignal::new(false);
    let generated_duration = RwSignal::new(0.0f64);
    let design_generated = RwSignal::new(false);
    let design_duration = RwSignal::new(0.0f64);
    let design_preset = RwSignal::new("Mujer joven".to_string());

    // Estado real del motor cuando corremos dentro de Tauri; mock en el navegador.
    Effect::new(move |_| {
        spawn_local(async move {
            if let Some(real) = bridge::engine_status().await {
                status.set(real);
            }
        });
    });

    let voice_name = move || VOICES[selected_voice.get()].name;
    let voice_meta = move || VOICES[selected_voice.get()].meta;

    let status_class = move || match status.get().state {
        EngineState::Starting => "status-pill warn",
        EngineState::Ready => "status-pill ok",
        EngineState::Generating => "status-pill busy",
        EngineState::Error => "status-pill err",
    };
    let status_label = move || match status.get().state {
        EngineState::Starting => "Iniciando…",
        EngineState::Ready => "Motor listo",
        EngineState::Generating => "Generando…",
        EngineState::Error => "Error",
    };

    let active_text = move || {
        if view.get() == View::Create {
            text.get()
        } else {
            design_text.get()
        }
    };
    let char_count = move || format!("{} caracteres", active_text().chars().count());
    let eta = move || {
        eta_seconds(&active_text(), steps.get())
            .map(|s| format!("ETA ~{s:.1} s"))
            .unwrap_or_else(|| "ETA —".to_string())
    };

    let generate = move || {
        let content = text.get();
        if content.trim().is_empty() {
            return;
        }
        let secs = eta_seconds(&content, steps.get()).unwrap_or(1.0);
        generated_duration.set((secs * 10.0).round() / 10.0);
        status.update(|s| {
            s.state = EngineState::Generating;
            s.message = "Sintetizando audio (mock)…".to_string();
        });
        Timeout::new(1900, move || {
            generated.set(true);
            status.update(|s| {
                s.state = EngineState::Ready;
                s.message = "Listo (mock). La síntesis real llega en el Slice 3.".to_string();
            });
        })
        .forget();
    };

    let design_generate = move || {
        let content = design_text.get();
        if content.trim().is_empty() {
            return;
        }
        let secs = eta_seconds(&content, steps.get()).unwrap_or(1.0);
        design_duration.set((secs * 10.0).round() / 10.0);
        status.update(|s| {
            s.state = EngineState::Generating;
            s.message = "Diseñando voz (mock)…".to_string();
        });
        Timeout::new(1900, move || {
            design_generated.set(true);
            status.update(|s| {
                s.state = EngineState::Ready;
                s.message = "Listo (mock). La síntesis real llega en el Slice 3.".to_string();
            });
        })
        .forget();
    };

    let generate_current = move || {
        if view.get() == View::Create {
            generate();
        } else {
            design_generate();
        }
    };

    let apply_preset = move |speed_value: f64, steps_value: f64, guidance_value: f64| {
        speed.set(speed_value);
        steps.set(steps_value);
        guidance.set(guidance_value);
    };

    view! {
        <div class="app">
            <header class="topbar">
                <div class="brand">
                    <div class="brand-mark"><Mic size=19 /></div>
                    <div class="brand-text">
                        <span class="brand-name">"Jimmkarri"</span>
                        <span class="brand-sub">"Voice Creator"</span>
                    </div>
                </div>

                <div class="topbar-center">
                    <div class="view-switch">
                        <button
                            class=move || if view.get() == View::Create { "switch-tab active" } else { "switch-tab" }
                            on:click=move |_| view.set(View::Create)
                        >
                            "Crear"
                        </button>
                        <button
                            class=move || if view.get() == View::Design { "switch-tab active" } else { "switch-tab" }
                            on:click=move |_| view.set(View::Design)
                        >
                            "Diseñar"
                        </button>
                    </div>
                </div>

                <div class="topbar-right">
                    <div class=status_class title=move || status.get().message>
                        <span class="status-dot"></span>
                        <span>{status_label}</span>
                    </div>
                    <div class="metrics">
                        <Metric label="CPU" value=14 color="#7dd3fc" />
                        <Metric label="GPU" value=6 color="#c4b5fd" />
                        <Metric label="RAM" value=32 color="#6ee7b7" />
                    </div>
                    <button class="icon-btn" title="Ajustes" on:click=move |_| settings_open.set(true)>
                        <Settings size=17 />
                    </button>
                </div>
            </header>

            <div class="shell">
                <aside class="sidebar">
                    <div class="side-tabs">
                        <button
                            class=move || if side_tab.get() == SideTab::Voices { "side-tab active" } else { "side-tab" }
                            on:click=move |_| side_tab.set(SideTab::Voices)
                        >
                            "Voces"
                        </button>
                        <button
                            class=move || if side_tab.get() == SideTab::History { "side-tab active" } else { "side-tab" }
                            on:click=move |_| side_tab.set(SideTab::History)
                        >
                            "Historial"
                        </button>
                    </div>

                    <div class="side-scroll" class:hidden=move || side_tab.get() != SideTab::Voices>
                        <div class="side-label">"Guardadas"</div>
                        {move || {
                            VOICES
                                .iter()
                                .enumerate()
                                .map(|(index, voice)| {
                                    let active = move || selected_voice.get() == index;
                                    view! {
                                        <button
                                            class=move || if active() { "voice-item active" } else { "voice-item" }
                                            on:click=move |_| {
                                                selected_voice.set(index);
                                                status.update(|s| {
                                                    s.state = EngineState::Ready;
                                                    s.message = format!("Voz seleccionada: {}", VOICES[index].name);
                                                });
                                            }
                                        >
                                            <span class="avatar">{voice.initials}</span>
                                            <span class="voice-copy">
                                                <span class="voice-name">{voice.name}</span>
                                                <span class="voice-meta">{voice.meta}</span>
                                            </span>
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                        <button
                            class="voice-item new"
                            on:click=move |_| {
                                status.update(|s| {
                                    s.state = EngineState::Ready;
                                    s.message = "Nueva voz: el alta real llega en el Slice 4.".to_string();
                                });
                            }
                        >
                            <span class="avatar plus"><Plus size=14 /></span>
                            <span class="voice-name">"Nueva voz"</span>
                        </button>
                        <p class="side-note">"Tus voces guardadas viven aquí. Selecciona una o crea una nueva."</p>
                    </div>

                    <div class="side-scroll" class:hidden=move || side_tab.get() != SideTab::History>
                        <div class="history-head">
                            <div class="side-label">"Todos los audios"</div>
                            <div class="history-tools">
                                <button class="icon-btn small" title="Abrir carpeta (mock)">
                                    <Folder size=15 />
                                </button>
                                <button class="icon-btn small" title="Actualizar (mock)">
                                    <Refresh size=15 />
                                </button>
                            </div>
                        </div>
                        {move || {
                            HISTORY
                                .iter()
                                .map(|(date, preview, voice, duration)| {
                                    view! {
                                        <button
                                            class="history-item"
                                            on:click=move |_| {
                                                status.update(|s| {
                                                    s.state = EngineState::Ready;
                                                    s.message = format!("Reproduciendo (mock): {preview}");
                                                });
                                            }
                                        >
                                            <span class="history-date">{*date}</span>
                                            <span class="history-text">{*preview}</span>
                                            <span class="history-meta">{format!("{voice} · {duration}")}</span>
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                        <p class="side-note">"Solo audios finales, sin filtros."</p>
                    </div>

                    <div class="side-footer">
                        <span class="status-dot"></span>
                        <span>"MLX · Apple Silicon"</span>
                    </div>
                </aside>

                <main class="main">
                    <div class="main-scroll">
                        <div class:hidden=move || view.get() != View::Create>
                            <div class="voice-header">
                                <div>
                                    <div class="eyebrow">"Voz seleccionada"</div>
                                    <h1>{voice_name}</h1>
                                    <p class="voice-sub">{voice_meta}</p>
                                </div>
                                <button
                                    class="ghost-btn"
                                    on:click=move |_| {
                                        status.update(|s| {
                                            s.state = EngineState::Ready;
                                            s.message = "Muestra de voz (mock)".to_string();
                                        });
                                    }
                                >
                                    <Play size=13 />
                                    "Muestra"
                                </button>
                            </div>

                            <div class="text-toolbar">
                                <span class="section-label">"Texto"</span>
                                <div class="toolbar-actions">
                                    <button
                                        class="ghost-btn"
                                        on:click=move |_| {
                                            status.update(|s| {
                                                s.state = EngineState::Ready;
                                                s.message = "Importar texto: llega en el Slice 4.".to_string();
                                            });
                                        }
                                    >
                                        <Upload size=14 />
                                        "Importar texto"
                                    </button>
                                    <select
                                        class="mini-select"
                                        prop:value=move || tag.get()
                                        on:change=move |ev| {
                                            let value = event_target_value(&ev);
                                            tag.set(value.clone());
                                            if !value.is_empty() {
                                                let current = text.get();
                                                let next = if current.trim().is_empty() {
                                                    value
                                                } else {
                                                    format!("{current}\n{value}")
                                                };
                                                text.set(next);
                                                tag.set(String::new());
                                            }
                                        }
                                    >
                                        {TAGS
                                            .iter()
                                            .map(|(value, label)| {
                                                view! { <option value=*value>{*label}</option> }
                                            })
                                            .collect_view()}
                                    </select>
                                </div>
                            </div>

                            <textarea
                                class="editor-text"
                                rows="7"
                                placeholder="Escribe o pega aquí el texto que quieres sintetizar…"
                                prop:value=move || text.get()
                                on:input=move |ev| text.set(event_target_value(&ev))
                            ></textarea>

                            <div class="meta-row">
                                <span>{move || {
                                    let count = split_segments(&text.get()).len();
                                    if count == 0 {
                                        "Se segmentará automáticamente".to_string()
                                    } else {
                                        format!("{count} segmentos · {}", eta())
                                    }
                                }}</span>
                                <span>{char_count}</span>
                            </div>

                            <div class="segments">
                                {move || {
                                    split_segments(&text.get())
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, segment)| {
                                            let duration = eta_seconds(&segment, steps.get()).unwrap_or(1.0);
                                            view! {
                                                <div class="segment">
                                                    <div class="segment-head">
                                                        <span>{format!("Segmento {}", index + 1)}</span>
                                                        <span class="segment-time">{format!("~{duration:.1} s")}</span>
                                                    </div>
                                                    <p class="segment-text">{segment}</p>
                                                    <button class="icon-btn small" title="Regenerar segmento (mock)">
                                                        <Refresh size=14 />
                                                    </button>
                                                </div>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                            <div class="empty-segments" class:hidden=move || !text.get().trim().is_empty()>
                                "La segmentación automática aparecerá aquí cuando escribas el texto."
                            </div>

                            <div class="result-strip" class:live=move || generated.get()>
                                <button
                                    class="play-button"
                                    disabled=move || !generated.get()
                                    on:click=move |_| {
                                        status.update(|s| {
                                            s.state = EngineState::Ready;
                                            s.message = "Reproduciendo el audio (mock)".to_string();
                                        });
                                    }
                                >
                                    <Play size=13 />
                                </button>
                                <div class="waveform">
                                    {(0..64)
                                        .map(|index| {
                                            let height = 6 + ((index * 17 + 11) % 26);
                                            view! {
                                                <span class="wave-bar" style=format!("height:{height}px")></span>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                                <div class="result-meta">
                                    <span>{move || {
                                        if generated.get() {
                                            format!("{:.1} s", generated_duration.get())
                                        } else {
                                            "Sin audio".to_string()
                                        }
                                    }}</span>
                                    <span class="mock-badge">"MOCK"</span>
                                </div>
                            </div>
                            <p class="status-line">{move || status.get().message}</p>
                        </div>

                        <div class:hidden=move || view.get() != View::Design>
                            <div class="voice-header">
                                <div>
                                    <div class="eyebrow">"Diseño de voz"</div>
                                    <h1>"Nueva voz"</h1>
                                    <p class="voice-sub">"Sin referencia · solo atributos"</p>
                                </div>
                                <span class="badge">"Beta"</span>
                            </div>

                            <div class="text-toolbar">
                                <span class="section-label">"Tipo de voz"</span>
                                <select
                                    class="mini-select"
                                    prop:value=move || design_preset.get()
                                    on:change=move |ev| design_preset.set(event_target_value(&ev))
                                >
                                    {PRESETS
                                        .iter()
                                        .map(|(label, _)| view! { <option value=*label>{*label}</option> })
                                        .collect_view()}
                                </select>
                            </div>

                            <textarea
                                class="editor-text"
                                rows="7"
                                placeholder="Describe el texto que dirá la voz…"
                                prop:value=move || design_text.get()
                                on:input=move |ev| design_text.set(event_target_value(&ev))
                            ></textarea>

                            <div class="meta-row">
                                <span>{move || {
                                    eta_seconds(&design_text.get(), steps.get())
                                        .map(|s| format!("ETA ~{s:.1} s"))
                                        .unwrap_or_else(|| "ETA —".to_string())
                                }}</span>
                                <span>{move || format!("{} caracteres", design_text.get().chars().count())}</span>
                            </div>

                            <div class="result-strip" class:live=move || design_generated.get()>
                                <button class="play-button" disabled=move || !design_generated.get()>
                                    <Play size=13 />
                                </button>
                                <div class="waveform">
                                    {(0..64)
                                        .map(|index| {
                                            let height = 6 + ((index * 13 + 7) % 26);
                                            view! {
                                                <span class="wave-bar" style=format!("height:{height}px")></span>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                                <div class="result-meta">
                                    <span>{move || {
                                        if design_generated.get() {
                                            format!("{:.1} s", design_duration.get())
                                        } else {
                                            "Sin audio".to_string()
                                        }
                                    }}</span>
                                    <span class="mock-badge">"MOCK"</span>
                                </div>
                            </div>
                            <p class="status-line">{move || status.get().message}</p>
                        </div>
                    </div>

                    <div class="bottom-area">
                        <div class="params-popover" class:hidden=move || !params_open.get()>
                            <div class="params-head">
                                <span>"Parámetros"</span>
                                <button class="icon-btn small" on:click=move |_| params_open.set(false)>
                                    <Close size=14 />
                                </button>
                            </div>
                            <div class="preset-row">
                                <button class="pill-btn" on:click=move |_| apply_preset(1.05, 16.0, 2.0)>
                                    "Rápido"
                                </button>
                                <button class="pill-btn active" on:click=move |_| apply_preset(1.0, 32.0, 2.0)>
                                    "Normal"
                                </button>
                                <button class="pill-btn" on:click=move |_| apply_preset(0.95, 48.0, 2.0)>
                                    "Alta"
                                </button>
                            </div>
                            <ParamSlider
                                label="Velocidad"
                                min=0.5
                                max=2.0
                                step=0.01
                                value=speed
                                decimals=2
                                suffix="×"
                                hint="1.0 = normal · >1 más rápido · <1 más lento"
                            />
                            <ParamSlider
                                label="Pasos de inferencia"
                                min=4.0
                                max=64.0
                                step=1.0
                                value=steps
                                decimals=0
                                hint="Más pasos = más calidad, más lento"
                            />
                            <ParamSlider
                                label="Guidance"
                                min=0.0
                                max=4.0
                                step=0.1
                                value=guidance
                                decimals=1
                                hint="Fuerza de la guía (CFG)"
                            />
                            <p class="params-note">
                                "El ETA se calibrará con medidas reales del motor en el Slice 8."
                            </p>
                        </div>

                        <div class="bottom-bar">
                            <select
                                class="lang-select"
                                prop:value=move || language.get()
                                on:change=move |ev| language.set(event_target_value(&ev))
                            >
                                {LANGS
                                    .iter()
                                    .map(|(code, label)| view! { <option value=*code>{*label}</option> })
                                    .collect_view()}
                            </select>
                            <button
                                class=move || if params_open.get() { "params-btn active" } else { "params-btn" }
                                on:click=move |_| params_open.update(|open| *open = !*open)
                            >
                                <Sliders size=15 />
                                "Parámetros"
                            </button>
                            <div class="bottom-spacer"></div>
                            <span class="eta-label">{eta}</span>
                            <button
                                class="btn-primary"
                                disabled=move || active_text().trim().is_empty()
                                on:click=move |_| generate_current()
                            >
                                {move || if view.get() == View::Create { "Sintetizar audio" } else { "Diseñar audio" }}
                            </button>
                        </div>
                    </div>
                </main>
            </div>

            <div class="modal-backdrop" class:hidden=move || !settings_open.get()>
                <div class="modal" role="dialog" aria-modal="true" aria-label="Ajustes">
                    <div class="modal-head">
                        <div>
                            <div class="eyebrow">"Ajustes"</div>
                            <h2>"Jimmkarri Voice Creator"</h2>
                        </div>
                        <button class="icon-btn" on:click=move |_| settings_open.set(false)>
                            <Close size=18 />
                        </button>
                    </div>

                    <div class="settings-section">
                        <h3>"Modelos"</h3>
                        <div class="model-row">
                            <div>
                                <span class="model-name">"OmniVoice"</span>
                                <span class="model-meta">"MLX bf16 · 1.5 GB"</span>
                            </div>
                            <span class="badge muted">"Pendiente"</span>
                        </div>
                        <div class="model-row">
                            <div>
                                <span class="model-name">"Whisper small"</span>
                                <span class="model-meta">"GGUF · ~0.4 GB"</span>
                            </div>
                            <span class="badge muted">"Pendiente"</span>
                        </div>
                        <div class="model-row">
                            <div>
                                <span class="model-name">"Engine pack MLX"</span>
                                <span class="model-meta">"Runtime · ~0.5 GB"</span>
                            </div>
                            <span class="badge muted">"Pendiente"</span>
                        </div>
                        <p class="settings-note">
                            "La descarga y aceptación de términos se implementan en el Slice 2."
                        </p>
                    </div>

                    <div class="settings-section">
                        <h3>"Motor"</h3>
                        <div class="kv"><span>"Backend"</span><span>"MLX (Apple Silicon)"</span></div>
                        <div class="kv"><span>"Estado"</span><span>{status_label}</span></div>
                        <div class="kv"><span>"Dispositivo"</span><span>"M4 · 17 GB"</span></div>
                    </div>

                    <div class="settings-section">
                        <h3>"Legal"</h3>
                        <p class="legal">
                            "OmniVoice se distribuye con pesos CC-BY-NC: uso no comercial. "
                            "No se permite suplantación, fraude ni clonación sin consentimiento. "
                            "Debes aceptar estos términos antes de descargar el modelo."
                        </p>
                    </div>

                    <div class="modal-foot">
                        <span>"v0.1.0 · Slice 1"</span>
                        <button class="btn-secondary" on:click=move |_| settings_open.set(false)>
                            "Cerrar"
                        </button>
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn Metric(label: &'static str, value: u8, color: &'static str) -> impl IntoView {
    view! {
        <div class="metric">
            <div class="metric-top">
                <span>{label}</span>
                <span>{format!("{value}%")}</span>
            </div>
            <div class="metric-track">
                <div class="metric-fill" style=format!("width:{value}%; background:{color}")></div>
            </div>
        </div>
    }
}

#[component]
fn ParamSlider(
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
    value: RwSignal<f64>,
    #[prop(default = 2)] decimals: usize,
    #[prop(default = "")] suffix: &'static str,
    #[prop(default = "")] hint: &'static str,
) -> impl IntoView {
    let apply = move |raw: String| {
        if let Ok(parsed) = raw.parse::<f64>() {
            value.set(parsed.clamp(min, max));
        }
    };

    view! {
        <div class="param">
            <div class="param-head">
                <span>{label}</span>
                <span class="param-value">{move || format!("{:.*}{}", decimals, value.get(), suffix)}</span>
            </div>
            <div class="param-row">
                <input
                    class="range"
                    type="range"
                    min=min.to_string()
                    max=max.to_string()
                    step=step.to_string()
                    prop:value=move || value.get().to_string()
                    on:input=move |ev| apply(event_target_value(&ev))
                />
                <input
                    class="num"
                    type="number"
                    min=min.to_string()
                    max=max.to_string()
                    step=step.to_string()
                    prop:value=move || format!("{:.*}", decimals, value.get())
                    on:change=move |ev| apply(event_target_value(&ev))
                />
            </div>
            {(!hint.is_empty()).then(|| view! { <p class="param-hint">{hint}</p> })}
        </div>
    }
}
