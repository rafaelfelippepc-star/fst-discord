"use strict";
// Tela de configuração do FST desktop. Fala com o Rust por comandos Tauri
// (get_config / save_config / connect). Sem bundler: usa o global
// window.__TAURI__ (withGlobalTauri no tauri.conf.json).

const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

let config = null;
let capturingField = null;

function setStatus(texto, erro) {
  const el = $("status");
  el.textContent = texto || "";
  el.className = erro ? "erro" : "ok";
}

function renderShortcuts() {
  document.querySelectorAll(".capture").forEach((btn) => {
    const valor = config[btn.dataset.field];
    btn.textContent = capturingField === btn.dataset.field
      ? "aperte a tecla… (Esc cancela)"
      : (valor || "nenhum");
    btn.classList.toggle("capturing", capturingField === btn.dataset.field);
  });
}

function readForm() {
  let url = $("server-url").value.trim();
  if (url && !/^https?:\/\//i.test(url)) url = "http://" + url;
  return {
    ...config,
    server_url: url,
    autostart: $("autostart").checked,
    minimize_to_tray: $("minimize-to-tray").checked,
  };
}

async function save() {
  config = readForm();
  await invoke("save_config", { config });
  $("server-url").value = config.server_url;
  renderShortcuts();
}

async function init() {
  try {
    config = await invoke("get_config");
  } catch (e) {
    setStatus("Não consegui ler a configuração: " + e, true);
    return;
  }
  $("server-url").value = config.server_url || "";
  $("autostart").checked = !!config.autostart;
  $("minimize-to-tray").checked = config.minimize_to_tray !== false;
  renderShortcuts();

  $("btn-save").addEventListener("click", async () => {
    try {
      await save();
      setStatus("Configurações salvas. Atalhos globais já valendo.");
    } catch (e) {
      setStatus(String(e), true);
    }
  });

  $("btn-connect").addEventListener("click", async () => {
    try {
      await save();
      if (!config.server_url) throw "Digite o endereço do servidor.";
      setStatus("Conectando em " + config.server_url + " …");
      await invoke("connect", { url: config.server_url });
    } catch (e) {
      setStatus(String(e), true);
    }
  });

  document.querySelectorAll(".capture").forEach((btn) => {
    btn.addEventListener("click", () => {
      capturingField = btn.dataset.field;
      renderShortcuts();
      btn.blur();
    });
    // Captura do botão do mouse global (campo ptt_mouse).
    btn.addEventListener("mousedown", (e) => {
      if (capturingField !== btn.dataset.field || e.button === 0) return;
      e.preventDefault();
      if (btn.dataset.field === "ptt_mouse") {
        const nome = { 1: "Mouse3", 2: "Mouse2", 3: "Mouse4", 4: "Mouse5" }[e.button];
        if (!nome) return;
        config.ptt_mouse = nome;
        capturingField = null;
        renderShortcuts();
        setStatus("Botão do mouse definido: " + nome + ". Clique em Salvar para valer.");
      } else {
        setStatus("Esse atalho é de teclado. Para o mouse, use o campo " +
          "\"Apertar para falar (mouse)\".", true);
      }
    });
    btn.addEventListener("contextmenu", (e) => {
      if (capturingField === btn.dataset.field) e.preventDefault();
    });
  });

  window.addEventListener("keydown", (e) => {
    if (!capturingField) return;
    e.preventDefault();
    if (e.key === "Escape") {
      capturingField = null;
      renderShortcuts();
      return;
    }
    if (e.key === "Backspace" || e.key === "Delete") {
      config[capturingField] = "";
      capturingField = null;
      renderShortcuts();
      setStatus("Atalho apagado. Clique em Salvar para valer.");
      return;
    }
    if (capturingField === "ptt_mouse") return; // espera o clique do mouse
    const acelerador = acceleratorFromEvent(e);
    if (!acelerador) return; // só modificador apertado: espera a tecla
    config[capturingField] = acelerador;
    capturingField = null;
    renderShortcuts();
    setStatus("Atalho definido: " + acelerador + ". Clique em Salvar para valer.");
  }, true);
}

// Converte o keydown no formato acelerador do Tauri ("F9", "Ctrl+Shift+M").
// Devolve null se só um modificador foi apertado.
function acceleratorFromEvent(e) {
  const code = e.code || "";
  if (["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
       "AltLeft", "AltRight", "MetaLeft", "MetaRight"].includes(code)) {
    return null;
  }
  let tecla = null;
  if (/^Key[A-Z]$/.test(code)) tecla = code.slice(3);
  else if (/^Digit[0-9]$/.test(code)) tecla = code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) tecla = code;
  else if (/^Numpad[0-9]$/.test(code)) tecla = "Num" + code.slice(6);
  else {
    const mapa = {
      Space: "Space", Enter: "Enter", Tab: "Tab", CapsLock: "CapsLock",
      ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
      Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
      Insert: "Insert", Pause: "Pause", ScrollLock: "ScrollLock",
      Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]",
      Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
      Backslash: "\\", Backquote: "`",
    };
    tecla = mapa[code] || null;
  }
  if (!tecla) return null;
  const partes = [];
  if (e.ctrlKey) partes.push("Ctrl");
  if (e.altKey) partes.push("Alt");
  if (e.shiftKey) partes.push("Shift");
  if (e.metaKey) partes.push("Super");
  partes.push(tecla);
  return partes.join("+");
}

document.addEventListener("DOMContentLoaded", init);
