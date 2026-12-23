(() => {
  // Tauri IPC helper
  const invoke = (cmd, args = {}) => {
    if (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) {
      return window.__TAURI__.core.invoke(cmd, args);
    }
    console.warn("Tauri API not available, simulating command:", cmd);
    return Promise.reject("Tauri not available");
  };

  const listen = (eventName, handler) => {
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      return window.__TAURI__.event.listen(eventName, handler);
    }
    return Promise.resolve(() => {});
  };

  // State
  let chatMode = true;
  let currentEmotion = "grinning_face";
  let profile = { nickname: "루아", has_forgotten_history: false };
  let config = { active_provider: "cloud", cloud: {}, local: {} };
  let chatHistory = [];
  let renderedMessages = [];
  let allEmojis = [];
  const emojiMap = new Map();
  let hasBackup = false;
  let lastBackupDate = null;
  let appPlatform = "macos";
  let isThinking = false;
  let bubbleTimer = null;
  let statusResetTimer = null;
  let lastRenderedDate = null;
  let lastRenderedRole = null;
  let activeModalTarget = null; // { reply, timestamp, rowElem }

  // DOM Elements
  const floatContainer = document.getElementById("float-container");
  const bubbleBox = document.getElementById("bubble-box");
  const bubbleText = document.getElementById("bubble-text");
  const faceImg = document.getElementById("face-img");
  const faceWrapper = document.getElementById("face-wrapper");
  const floatInputBox = document.getElementById("float-input-box");
  const floatInput = document.getElementById("float-input");

  const chatPanel = document.getElementById("chat-panel");
  const nickLabel = document.getElementById("nick-label");
  const statusLabel = document.getElementById("status-label");
  const providerBtn = document.getElementById("provider-btn");
  const backupBtn = document.getElementById("backup-btn");
  const settingsBtn = document.getElementById("settings-btn");
  const collapseBtn = document.getElementById("collapse-btn");
  const minimizeBtn = document.getElementById("minimize-btn");
  const closeBtn = document.getElementById("close-btn");
  const chatScroll = document.getElementById("chat-scroll");
  const msgContainer = document.getElementById("msg-container");
  const chatInput = document.getElementById("chat-input");

  const emojiModal = document.getElementById("emoji-modal");
  const emojiModalBackdrop = document.getElementById("emoji-modal-backdrop");
  const emojiModalClose = document.getElementById("emoji-modal-close");
  const emojiSearchInput = document.getElementById("emoji-search-input");
  const emojiGrid = document.getElementById("emoji-grid");

  const settingsModal = document.getElementById("settings-modal");
  const settingsModalBackdrop = document.getElementById("settings-modal-backdrop");
  const settingsModalClose = document.getElementById("settings-modal-close");
  const settingsCancelBtn = document.getElementById("settings-cancel-btn");
  const settingsSaveBtn = document.getElementById("settings-save-btn");

  const radioGemini = document.getElementById("radio-gemini") || document.getElementById("radio-cloud");
  const radioOpenai = document.getElementById("radio-openai");
  const radioClaude = document.getElementById("radio-claude");
  const radioLocal = document.getElementById("radio-local");

  const cfgTemperatureRange = document.getElementById("cfg-temperature-range");
  const cfgTemperatureNum = document.getElementById("cfg-temperature-num");
  const cfgTopPRange = document.getElementById("cfg-top-p-range");
  const cfgTopPNum = document.getElementById("cfg-top-p-num");
  const cfgMinPRange = document.getElementById("cfg-min-p-range");
  const cfgMinPNum = document.getElementById("cfg-min-p-num");
  const samplingAppliedBadge = document.getElementById("sampling-applied-badge");
  const themePickerGrid = document.getElementById("theme-picker-grid");
  const btnAddCustomTheme = document.getElementById("btn-add-custom-theme");
  const customThemeForm = document.getElementById("custom-theme-form");
  const customThemeFormTitle = document.getElementById("custom-theme-form-title");
  const customThemeName = document.getElementById("custom-theme-name");
  const customThemeBg = document.getElementById("custom-theme-bg");
  const customThemeText = document.getElementById("custom-theme-text");
  const customThemeUserBg = document.getElementById("custom-theme-user-bg");
  const customThemeUserText = document.getElementById("custom-theme-user-text");
  const customThemeAsstBg = document.getElementById("custom-theme-asst-bg");
  const customThemeAsstText = document.getElementById("custom-theme-asst-text");
  const customThemeBgHex = document.getElementById("custom-theme-bg-hex");
  const customThemeTextHex = document.getElementById("custom-theme-text-hex");
  const customThemeUserBgHex = document.getElementById("custom-theme-user-bg-hex");
  const customThemeUserTextHex = document.getElementById("custom-theme-user-text-hex");
  const customThemeAsstBgHex = document.getElementById("custom-theme-asst-bg-hex");
  const customThemeAsstTextHex = document.getElementById("custom-theme-asst-text-hex");
  const btnSaveCustomTheme = document.getElementById("btn-save-custom-theme");
  const btnCancelCustomTheme = document.getElementById("btn-cancel-custom-theme");
  const btnDownloadThemeTemplate = document.getElementById("btn-download-theme-template");
  const btnImportTheme = document.getElementById("btn-import-theme");
  const themeFileInput = document.getElementById("theme-file-input");
  const themeActionStatus = document.getElementById("theme-action-status");
  const btnSyncAppleMusic = document.getElementById("btn-sync-apple-music");
  const btnClearAppleMusic = document.getElementById("btn-clear-apple-music");
  const musicSyncStatus = document.getElementById("music-sync-status");
  const musicSyncPlaylists = document.getElementById("music-sync-playlists");
  const btnOpenBackupDir = document.getElementById("btn-open-backup-dir");
  const btnPickBackupDir = document.getElementById("btn-pick-backup-dir");
  const cfgBackupDir = document.getElementById("cfg-backup-dir");
  const btnApplyBackupDir = document.getElementById("btn-apply-backup-dir");
  const btnResetBackupDir = document.getElementById("btn-reset-backup-dir");
  const backupInfoStatus = document.getElementById("backup-info-status");
  const radioStorageJson = document.getElementById("radio-storage-json");
  const radioStoragePostgres = document.getElementById("radio-storage-postgres");
  const storagePostgresFields = document.getElementById("storage-postgres-fields");
  const cfgDtokDbUrl = document.getElementById("cfg-dtok-db-url");
  const toggleDtokDbUrlVisibility = document.getElementById("toggle-dtok-db-url-visibility");
  const btnApplyStorageDb = document.getElementById("btn-apply-storage-db");
  const btnTestAppDb = document.getElementById("btn-test-app-db");
  const btnMigrateJsonDb = document.getElementById("btn-migrate-json-db");
  const storageDbStatus = document.getElementById("storage-db-status");
  const cfgWebhookEnabled = document.getElementById("cfg-webhook-enabled");
  const webhookFields = document.getElementById("webhook-fields");
  const radioWebhookHttp = document.getElementById("radio-webhook-http");
  const radioWebhookPostgres = document.getElementById("radio-webhook-postgres");
  const webhookHttpFields = document.getElementById("webhook-http-fields");
  const webhookPostgresFields = document.getElementById("webhook-postgres-fields");
  const cfgWebhookUseAppDb = document.getElementById("cfg-webhook-use-app-db");
  const webhookDbUrlRow = document.getElementById("webhook-db-url-row");
  const cfgWebhookDbUrl = document.getElementById("cfg-webhook-db-url");
  const toggleWebhookDbUrlVisibility = document.getElementById("toggle-webhook-db-url-visibility");
  const btnApplyWebhookDb = document.getElementById("btn-apply-webhook-db");
  const btnTestWebhookDb = document.getElementById("btn-test-webhook-db");
  const cfgWebhookUrl = document.getElementById("cfg-webhook-url");
  const btnApplyWebhook = document.getElementById("btn-apply-webhook");
  const cfgWebhookVisibility = document.getElementById("cfg-webhook-visibility");
  const cfgWebhookTonePrompt = document.getElementById("cfg-webhook-tone-prompt");
  const webhookConfigStatus = document.getElementById("webhook-config-status");
  const webhookCaptureBar = document.getElementById("webhook-capture-bar");
  const webhookCaptureText = document.getElementById("webhook-capture-text");
  const btnWebhookVisibility = document.getElementById("btn-webhook-visibility");
  const btnWebhookSend = document.getElementById("btn-webhook-send");
  const btnWebhookDismiss = document.getElementById("btn-webhook-dismiss");
  let samplingDebounceTimer = null;
  let samplingBadgeTimer = null;
  let currentTheme = "warm-paper";
  let currentCustomThemes = [];
  let editingCustomThemeId = null;
  let pendingWebhookCandidate = null;
  let pendingRequestSeq = 0;
  let pendingBubbleEl = null;
  let pendingElapsedTimer = null;
  let pendingStartedAt = 0;
  let pendingStatusPrefix = "응답 대기 중";
  let isTempStatusActive = false;

  const BUILTIN_THEMES = [
    { id: "warm-paper", name: "웜 페이퍼", desc: "기본 · 난시 편함", bg: "#F6F3EC", border: "#D8D0C0", text: "#2B2825", accent: "#446A9E", userText: "#FAF8F4", assistant: "#EAE4D9", asstText: "#2B2825" },
    { id: "sage-mist", name: "세이지 미스트", desc: "눈 피로 완화", bg: "#ECF2EC", border: "#C5D5C7", text: "#202D24", accent: "#3B745D", userText: "#F4FAF6", assistant: "#DDE8DE", asstText: "#202D24" },
    { id: "lavender-paper", name: "소프트 라벤더", desc: "차분한 쿨톤", bg: "#F1F0F7", border: "#CFCDE0", text: "#272536", accent: "#5B65B0", userText: "#F8F7FC", assistant: "#E4E2F0", asstText: "#272536" },
    { id: "soft-slate", name: "소프트 슬레이트", desc: "저대비 다크", bg: "#2B2F3A", border: "#4A5163", text: "#DDD9D0", accent: "#4F72B3", userText: "#F2EFE9", assistant: "#3A3F4D", asstText: "#DDD9D0" },
    { id: "obsidian-black", name: "옵시디언 블랙", desc: "기존 다크 글래스", bg: "#16171C", border: "#343742", text: "#F5F5F7", accent: "#5E84E2", userText: "#FFFFFF", assistant: "#2C2D35", asstText: "#F5F5F7" },
  ];

  const CUSTOM_THEME_VAR_KEYS = [
    "--panel-bg", "--panel-border",
    "--float-bubble-bg", "--float-bubble-border", "--float-bubble-text",
    "--float-input-bg", "--float-input-focus-bg", "--float-input-text", "--float-input-border",
    "--text-primary", "--text-secondary", "--text-muted", "--text-faint",
    "--surface-1", "--surface-2", "--surface-3", "--input-bg", "--input-focus-bg",
    "--border-subtle", "--border-default", "--border-strong", "--divider-color",
    "--scrollbar-thumb", "--scrollbar-thumb-hover",
    "--accent", "--accent-hover", "--accent-soft", "--accent-border", "--accent-text",
    "--bubble-user-bg", "--bubble-user-text",
    "--bubble-assistant-bg", "--bubble-assistant-hover-bg", "--bubble-assistant-border", "--bubble-assistant-text",
    "--bubble-radius", "--bubble-font-size",
    "--avatar-bg", "--avatar-border", "--avatar-hover-bg",
    "--modal-bg", "--modal-border",
    "--select-option-bg", "--select-option-text",
    "--section-title",
  ];

  const settingSectionGemini = document.getElementById("setting-section-gemini") || document.getElementById("setting-section-cloud");
  const settingSectionOpenai = document.getElementById("setting-section-openai");
  const settingSectionClaude = document.getElementById("setting-section-claude");
  const settingSectionLocal = document.getElementById("setting-section-local");

  const cfgGeminiKey = document.getElementById("cfg-gemini-key");
  const toggleGeminiKeyVisibility = document.getElementById("toggle-gemini-key-visibility") || document.getElementById("toggle-key-visibility");
  const cfgCloudPrimary = document.getElementById("cfg-cloud-primary");
  const cfgCloudFallback = document.getElementById("cfg-cloud-fallback");
  const cfgCloudUrl = document.getElementById("cfg-cloud-url");

  const cfgOpenaiKey = document.getElementById("cfg-openai-key");
  const toggleOpenaiKeyVisibility = document.getElementById("toggle-openai-key-visibility");
  const cfgOpenaiModel = document.getElementById("cfg-openai-model");
  const cfgOpenaiUrl = document.getElementById("cfg-openai-url");

  const cfgClaudeKey = document.getElementById("cfg-claude-key");
  const toggleClaudeKeyVisibility = document.getElementById("toggle-claude-key-visibility");
  const cfgClaudeModel = document.getElementById("cfg-claude-model");
  const cfgClaudeUrl = document.getElementById("cfg-claude-url");

  const localPresetSelect = document.getElementById("local-preset-select");
  const btnAddCustomPreset = document.getElementById("btn-add-custom-preset");
  const btnDelCustomPreset = document.getElementById("btn-del-custom-preset");
  const customPresetForm = document.getElementById("custom-preset-form");
  const customName = document.getElementById("custom-name");
  const customUrl = document.getElementById("custom-url");
  const customModel = document.getElementById("custom-model");
  const customKey = document.getElementById("custom-key");
  const btnSaveCustomPreset = document.getElementById("btn-save-custom-preset");
  const btnCancelCustomPreset = document.getElementById("btn-cancel-custom-preset");

  const cfgLocalUrl = document.getElementById("cfg-local-url");
  const cfgLocalModel = document.getElementById("cfg-local-model");
  const cfgLocalKey = document.getElementById("cfg-local-key");

  const BUILTIN_LOCAL_PRESETS = {
    "ollama": {
      name: "Ollama (localhost:11434)",
      url: "http://localhost:11434/v1/chat/completions",
      model: "llama3.2",
      key: "ollama",
    },
    "lm-studio": {
      name: "LM Studio (localhost:1234)",
      url: "http://localhost:1234/v1/chat/completions",
      model: "local-model",
      key: "not-needed",
    },
    "llama.cpp": {
      name: "llama.cpp server (localhost:8080)",
      url: "http://localhost:8080/v1/chat/completions",
      model: "default",
      key: "not-needed",
    },
    "mlx": {
      name: "MLX Server (localhost:8080)",
      url: "http://localhost:8080/v1/chat/completions",
      model: "mlx-community/gemma-4-31b-6bit",
      key: "not-needed",
    },
  };
  let currentCustomPresets = [];

  // Audio Beep generator for alarms
  function playAlarmBeep() {
    try {
      const audioCtx = new (window.AudioContext || window.webkitAudioContext)();
      const osc = audioCtx.createOscillator();
      const gain = audioCtx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(587.33, audioCtx.currentTime); // D5
      osc.frequency.setValueAtTime(880, audioCtx.currentTime + 0.15); // A5
      gain.gain.setValueAtTime(0.3, audioCtx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, audioCtx.currentTime + 0.45);
      osc.connect(gain);
      gain.connect(audioCtx.destination);
      osc.start();
      osc.stop(audioCtx.currentTime + 0.45);
    } catch (e) {
      console.warn("AudioContext error:", e);
    }
  }

  function shakeWindow() {
    const target = chatMode ? chatPanel : floatContainer;
    target.classList.remove("shake-animation");
    void target.offsetWidth; // Trigger reflow
    target.classList.add("shake-animation");
    setTimeout(() => {
      target.classList.remove("shake-animation");
    }, 450);
  }

  function getDefaultStatusText() {
    if (hasBackup && lastBackupDate) {
      return `온라인 · 마지막 백업일(${lastBackupDate})`;
    }
    if (hasBackup) {
      return "온라인 · 백업됨";
    }
    return "온라인 · 최근 20일 대화 보관";
  }

  function getProviderWaitLabel(prov) {
    if (prov === "local") return "Local 모델 대기 중";
    if (prov === "openai") return "ChatGPT 대기 중";
    if (prov === "claude") return "Claude 대기 중";
    return "Gemini 대기 중";
  }

  function getProviderDisplayLabel(prov) {
    if (prov === "local") return `로컬 LLM (${config.local?.model || "local"})`;
    if (prov === "openai") return `ChatGPT (${config.openai?.model || "gpt-4o-mini"})`;
    if (prov === "claude") return `Claude (${config.claude?.model || "claude"})`;
    return `Gemini (${config.cloud?.primary_model || "gemini"})`;
  }

  function formatPendingStatusText() {
    const elapsedSec = Math.max(0, Math.floor((Date.now() - pendingStartedAt) / 1000));
    return `${pendingStatusPrefix} · ${elapsedSec}s`;
  }

  function setTemporaryStatus(text, durationMs = 3000) {
    if (statusResetTimer) {
      clearTimeout(statusResetTimer);
    }
    isTempStatusActive = true;
    statusLabel.textContent = text;
    statusResetTimer = setTimeout(() => {
      statusResetTimer = null;
      isTempStatusActive = false;
      statusLabel.textContent = isThinking ? formatPendingStatusText() : getDefaultStatusText();
    }, durationMs);
  }

  function refreshProviderButton() {
    const prov = config.active_provider || "gemini";
    if (prov === "local") {
      const modelShort = (config.local?.model || "local").split("/").pop().slice(0, 14);
      providerBtn.textContent = "Local";
      providerBtn.className = "btn btn-provider local";
      providerBtn.title = `현재 로컬 LLM 사용 중 (${modelShort}) · 클릭 시 Gemini 전환`;
    } else if (prov === "openai") {
      const modelShort = (config.openai?.model || "gpt-4o-mini").slice(0, 14);
      providerBtn.textContent = "ChatGPT";
      providerBtn.className = "btn btn-provider openai";
      providerBtn.title = `현재 ChatGPT(OpenAI) 사용 중 (${modelShort}) · 클릭 시 Claude 전환`;
    } else if (prov === "claude") {
      const modelShort = (config.claude?.model || "claude-3-5-haiku").replace("claude-", "").slice(0, 14);
      providerBtn.textContent = "Claude";
      providerBtn.className = "btn btn-provider claude";
      providerBtn.title = `현재 Claude(Anthropic) 사용 중 (${modelShort}) · 클릭 시 Local 전환`;
    } else {
      const modelShort = (config.cloud?.primary_model || "gemini").replace("gemini-", "").slice(0, 14);
      providerBtn.textContent = "Gemini";
      providerBtn.className = "btn btn-provider gemini";
      providerBtn.title = `현재 Google Gemini 사용 중 (${modelShort}) · 클릭 시 ChatGPT 전환`;
    }
  }

  function setEmotion(emotionName, saveCurrent = true) {
    if (!emotionName) {
      emotionName = currentEmotion;
    } else if (saveCurrent) {
      currentEmotion = emotionName;
    }

    const dataUrl = emojiMap.get(emotionName) || emojiMap.get("grinning_face") || allEmojis[0]?.data_url || "";
    if (dataUrl) {
      faceImg.src = dataUrl;
    }
  }

  function showBubble(text, timeoutMs = 12000) {
    bubbleText.textContent = text;
    bubbleBox.classList.remove("hidden");
    if (bubbleTimer) {
      clearTimeout(bubbleTimer);
    }
    if (timeoutMs > 0) {
      bubbleTimer = setTimeout(() => {
        if (!isThinking) {
          bubbleBox.classList.add("hidden");
        }
      }, timeoutMs);
    }
  }

  function scrollToBottom() {
    requestAnimationFrame(() => {
      chatScroll.scrollTop = chatScroll.scrollHeight;
    });
  }

  // Toggle between Mini Floating and Dark Glass Chat
  async function toggleChatMode(openChat = null) {
    if (openChat === null) {
      chatMode = !chatMode;
    } else {
      chatMode = openChat;
    }

    if (chatMode) {
      floatContainer.classList.add("hidden");
      chatPanel.classList.remove("hidden");
      await invoke("resize_window_for_mode", { mode: "chat" }).catch(() => {});
      chatInput.focus();
      scrollToBottom();
    } else {
      chatPanel.classList.add("hidden");
      floatContainer.classList.remove("hidden");
      await invoke("resize_window_for_mode", { mode: "mini" }).catch(() => {});
      if (!floatInputBox.classList.contains("hidden")) {
        floatInput.focus();
      }
    }
  }

  // Formatting helpers
  function formatDateDivider(dateStr) {
    try {
      const parts = dateStr.split("-");
      if (parts.length === 3) {
        const d = new Date(parseInt(parts[0]), parseInt(parts[1]) - 1, parseInt(parts[2]));
        const weekdays = ["일", "월", "화", "수", "목", "금", "토"];
        return `${parts[0]}년 ${parseInt(parts[1])}월 ${parseInt(parts[2])}일 (${weekdays[d.getDay()]})`;
      }
    } catch (_) {}
    return dateStr;
  }

  function appendSystemNotice(text) {
    const row = document.createElement("div");
    row.className = "system-notice";
    const badge = document.createElement("div");
    badge.className = "system-notice-badge";
    badge.textContent = text;
    row.appendChild(badge);
    msgContainer.appendChild(row);
    scrollToBottom();
  }

  function appendChatBubble(role, text, timestamp = null, emotion = null) {
    const now = new Date();
    const pad = (n) => String(n).padStart(2, "0");
    const defaultTs = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`;
    const ts = timestamp || defaultTs;

    const [datePart, timePart] = ts.includes(" ") ? ts.split(" ") : [ts, ""];

    // Date divider check
    if (lastRenderedDate !== datePart) {
      lastRenderedDate = datePart;
      lastRenderedRole = null;

      const divider = document.createElement("div");
      divider.className = "date-divider";
      divider.innerHTML = `
        <div class="date-divider-line"></div>
        <div class="date-divider-text">${formatDateDivider(datePart)}</div>
        <div class="date-divider-line"></div>
      `;
      msgContainer.appendChild(divider);
    }

    const row = document.createElement("div");
    row.className = `msg-row role-${role}`;
    if (lastRenderedRole && lastRenderedRole !== role) {
      row.classList.add("spacing-top");
    }
    lastRenderedRole = role;

    const bubble = document.createElement("div");
    bubble.className = "bubble";
    bubble.textContent = text;

    const meta = document.createElement("div");
    meta.className = "msg-meta";

    const timeSpan = document.createElement("span");
    timeSpan.className = "msg-time";
    timeSpan.textContent = timePart || "";

    if (role === "user") {
      meta.appendChild(timeSpan);
      row.appendChild(meta);
      row.appendChild(bubble);
    } else {
      // Assistant message: 36px left emotion avatar + star button + right-click emoji picker
      const emo = emotion || currentEmotion || "grinning_face";
      const avatarDiv = document.createElement("div");
      avatarDiv.className = "msg-avatar";
      avatarDiv.title = `루아 표정: ${emo} (우클릭하여 교정)`;

      const avatarImg = document.createElement("img");
      avatarImg.src = emojiMap.get(emo) || emojiMap.get("grinning_face") || allEmojis[0]?.data_url || "";
      avatarImg.alt = emo;
      avatarDiv.appendChild(avatarImg);

      const targetPickerData = {
        reply: text,
        timestamp: ts,
        avatarImg: avatarImg,
        avatarDiv: avatarDiv,
        bubbleElem: bubble,
        rowElem: row,
      };

      // Right-click on avatar opens Emoji Grid Picker Modal
      avatarDiv.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        openEmojiPickerModal(targetPickerData);
      });

      // Right-click on bubble also opens Emoji Grid Picker Modal
      bubble.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        openEmojiPickerModal(targetPickerData);
      });

      const starBtn = document.createElement("button");
      starBtn.className = "star-btn";
      starBtn.textContent = "☆";
      starBtn.title = "베스트 대화 샘플로 LoRA 학습 풀에 저장/해제";

      // Async check starred status
      invoke("check_lora_starred", { reply: text, timestamp: ts })
        .then((starred) => {
          if (starred) {
            starBtn.textContent = "★";
            starBtn.classList.add("starred");
          }
        })
        .catch(() => {});

      starBtn.addEventListener("click", async (e) => {
        e.stopPropagation();
        try {
          const sliceIndex = renderedMessages.findIndex((m) => m.content === text && m.timestamp === ts);
          const startCtx = Math.max(0, sliceIndex - 4);
          const ctxSlice = renderedMessages.slice(startCtx, Math.max(0, sliceIndex));

          const res = await invoke("toggle_lora", {
            contextMessages: ctxSlice,
            reply: text,
            emotion: emotion || currentEmotion,
            timestamp: ts,
          });

          if (res.starred) {
            starBtn.textContent = "★";
            starBtn.classList.add("starred");
            setTemporaryStatus(`LoRA 학습 풀 저장됨 (총 ${res.total_count}개)`);
          } else {
            starBtn.textContent = "☆";
            starBtn.classList.remove("starred");
            setTemporaryStatus(`LoRA 학습 풀에서 제외됨 (총 ${res.total_count}개)`);
          }
        } catch (err) {
          console.error("LoRA toggle error:", err);
        }
      });

      meta.appendChild(starBtn);
      meta.appendChild(timeSpan);

      row.appendChild(avatarDiv);
      row.appendChild(bubble);
      row.appendChild(meta);
    }

    msgContainer.appendChild(row);
    renderedMessages.push({ role, content: text, timestamp: ts, emotion });
    scrollToBottom();
  }

  // Emoji Grid Picker Modal Logic
  function openEmojiPickerModal(target) {
    activeModalTarget = target;
    emojiSearchInput.value = "";
    renderEmojiGrid("");
    emojiModal.classList.remove("hidden");
    emojiSearchInput.focus();
  }

  function closeEmojiPickerModal() {
    emojiModal.classList.add("hidden");
    activeModalTarget = null;
  }

  // Settings Modal Logic
  function hexToRgb(hex) {
    const clean = String(hex || "").replace("#", "").trim();
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) return { r: 246, g: 243, b: 236 };
    return {
      r: parseInt(clean.slice(0, 2), 16),
      g: parseInt(clean.slice(2, 4), 16),
      b: parseInt(clean.slice(4, 6), 16),
    };
  }

  function rgbToHex({ r, g, b }) {
    const toHex = (n) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
    return `#${toHex(r)}${toHex(g)}${toHex(b)}`.toUpperCase();
  }

  function rgbaStr({ r, g, b }, a) {
    return `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${a})`;
  }

  function mixRgb(a, b, ratio) {
    return {
      r: a.r * (1 - ratio) + b.r * ratio,
      g: a.g * (1 - ratio) + b.g * ratio,
      b: a.b * (1 - ratio) + b.b * ratio,
    };
  }

  function relativeLuminance({ r, g, b }) {
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
  }

  function computeCustomThemeVars(ct) {
    const bg = hexToRgb(ct.bg_color);
    const text = hexToRgb(ct.text_color);
    const accent = hexToRgb(ct.accent_color);
    const asst = hexToRgb(ct.assistant_bubble_color);
    const userBubbleHex = ct.user_bubble_color || ct.accent_color;
    const userBubbleRgb = hexToRgb(userBubbleHex);
    const white = { r: 255, g: 255, b: 255 };
    const black = { r: 20, g: 20, b: 24 };

    const isDark = relativeLuminance(bg) < 0.42;
    const baseTheme = isDark ? "soft-slate" : "warm-paper";
    const panelOpacity = Number.isFinite(ct.panel_opacity) ? Math.min(1.0, Math.max(0.75, ct.panel_opacity)) : 0.96;
    const bubbleRadius = Number.isFinite(ct.bubble_radius) ? Math.min(22, Math.max(4, ct.bubble_radius)) : 13;
    const fontSize = Number.isFinite(ct.font_size) ? Math.min(16, Math.max(11, ct.font_size)) : 12.5;

    const accentHover = rgbToHex(mixRgb(accent, isDark ? white : black, 0.14));
    const accentText = isDark
      ? rgbToHex(mixRgb(accent, white, 0.55))
      : rgbToHex(mixRgb(accent, black, 0.28));
    const userBubbleText = ct.user_bubble_text_color
      || (relativeLuminance(userBubbleRgb) > 0.56 ? "#1E1D1B" : "#FAF8F4");
    const assistantBubbleText = ct.assistant_bubble_text_color || ct.text_color;
    const asstHover = rgbToHex(mixRgb(asst, isDark ? white : black, 0.06));
    const inputRgb = ct.input_bg_color
      ? hexToRgb(ct.input_bg_color)
      : mixRgb(bg, white, isDark ? 0.08 : 0.45);
    const inputFocusRgb = mixRgb(inputRgb, white, isDark ? 0.08 : 0.35);
    const modalRgb = mixRgb(bg, white, isDark ? 0.02 : 0.18);
    const borderRgb = ct.border_color ? hexToRgb(ct.border_color) : text;
    const borderAlphaDefault = ct.border_color ? 0.7 : (isDark ? 0.16 : 0.22);
    const borderAlphaSubtle = ct.border_color ? 0.45 : (isDark ? 0.1 : 0.14);
    const mutedColor = ct.muted_text_color || rgbaStr(text, 0.56);

    return {
      baseTheme,
      vars: {
        "--panel-bg": rgbaStr(bg, panelOpacity),
        "--panel-border": rgbaStr(borderRgb, borderAlphaDefault),
        "--float-bubble-bg": rgbaStr(modalRgb, Math.min(0.98, panelOpacity)),
        "--float-bubble-border": rgbaStr(borderRgb, borderAlphaDefault),
        "--float-bubble-text": assistantBubbleText,
        "--float-input-bg": rgbaStr(inputRgb, 0.96),
        "--float-input-focus-bg": rgbaStr(inputFocusRgb, 0.98),
        "--float-input-text": ct.text_color,
        "--float-input-border": rgbaStr(borderRgb, borderAlphaDefault),
        "--text-primary": ct.text_color,
        "--text-secondary": rgbaStr(text, 0.78),
        "--text-muted": mutedColor,
        "--text-faint": rgbaStr(text, 0.44),
        "--surface-1": rgbaStr(text, 0.05),
        "--surface-2": rgbaStr(text, 0.1),
        "--surface-3": rgbaStr(text, 0.16),
        "--input-bg": rgbaStr(inputRgb, 0.92),
        "--input-focus-bg": rgbaStr(inputFocusRgb, 0.98),
        "--border-subtle": rgbaStr(borderRgb, borderAlphaSubtle),
        "--border-default": rgbaStr(borderRgb, borderAlphaDefault),
        "--border-strong": rgbaStr(borderRgb, Math.min(1, borderAlphaDefault + 0.14)),
        "--divider-color": rgbaStr(borderRgb, borderAlphaSubtle),
        "--scrollbar-thumb": rgbaStr(text, 0.22),
        "--scrollbar-thumb-hover": rgbaStr(text, 0.38),
        "--accent": ct.accent_color,
        "--accent-hover": accentHover,
        "--accent-soft": rgbaStr(accent, isDark ? 0.22 : 0.14),
        "--accent-border": rgbaStr(accent, 0.48),
        "--accent-text": accentText,
        "--bubble-user-bg": userBubbleHex,
        "--bubble-user-text": userBubbleText,
        "--bubble-assistant-bg": ct.assistant_bubble_color,
        "--bubble-assistant-hover-bg": asstHover,
        "--bubble-assistant-border": rgbaStr(borderRgb, borderAlphaSubtle),
        "--bubble-assistant-text": assistantBubbleText,
        "--bubble-radius": `${bubbleRadius}px`,
        "--bubble-font-size": `${fontSize}px`,
        "--avatar-bg": rgbaStr(inputRgb, 0.85),
        "--avatar-border": rgbaStr(borderRgb, borderAlphaSubtle),
        "--avatar-hover-bg": rgbaStr(inputFocusRgb, 0.96),
        "--modal-bg": rgbaStr(modalRgb, 0.98),
        "--modal-border": rgbaStr(borderRgb, borderAlphaDefault),
        "--select-option-bg": ct.bg_color,
        "--select-option-text": ct.text_color,
        "--section-title": accentText,
      },
    };
  }

  function clearCustomThemeInlineVars() {
    for (const k of CUSTOM_THEME_VAR_KEYS) {
      document.documentElement.style.removeProperty(k);
    }
  }

  function getThemeDisplayName(themeId) {
    const builtin = BUILTIN_THEMES.find((t) => t.id === themeId);
    if (builtin) return builtin.name;
    if (themeId && themeId.startsWith("custom:")) {
      const cid = themeId.slice("custom:".length);
      const ct = currentCustomThemes.find((t) => t.id === cid);
      if (ct) return ct.name;
    }
    return "웜 페이퍼";
  }

  function applyCustomThemePreview(ct) {
    const { baseTheme, vars } = computeCustomThemeVars(ct);
    document.documentElement.setAttribute("data-theme", baseTheme);
    for (const [k, v] of Object.entries(vars)) {
      document.documentElement.style.setProperty(k, v);
    }
    return { baseTheme, vars };
  }

  function applyThemeVisual(themeId) {
    const builtin = BUILTIN_THEMES.find((t) => t.id === themeId);
    if (builtin) {
      currentTheme = builtin.id;
      clearCustomThemeInlineVars();
      document.documentElement.setAttribute("data-theme", builtin.id);
      try {
        localStorage.setItem("dtok_theme", builtin.id);
        localStorage.removeItem("dtok_custom_theme_vars");
      } catch (_) {}
      updateActiveThemeCardHighlight();
      return builtin.id;
    }

    if (themeId && themeId.startsWith("custom:")) {
      const cid = themeId.slice("custom:".length);
      const ct = currentCustomThemes.find((t) => t.id === cid);
      if (ct) {
        currentTheme = themeId;
        const { baseTheme, vars } = applyCustomThemePreview(ct);
        try {
          localStorage.setItem("dtok_theme", baseTheme);
          localStorage.setItem("dtok_custom_theme_vars", JSON.stringify(vars));
        } catch (_) {}
        updateActiveThemeCardHighlight();
        return themeId;
      }
    }

    currentTheme = "warm-paper";
    clearCustomThemeInlineVars();
    document.documentElement.setAttribute("data-theme", "warm-paper");
    try {
      localStorage.setItem("dtok_theme", "warm-paper");
      localStorage.removeItem("dtok_custom_theme_vars");
    } catch (_) {}
    updateActiveThemeCardHighlight();
    return "warm-paper";
  }

  function updateActiveThemeCardHighlight() {
    if (!themePickerGrid) return;
    themePickerGrid.querySelectorAll(".theme-card").forEach((card) => {
      if (card.dataset.themeId === currentTheme) {
        card.classList.add("active");
      } else {
        card.classList.remove("active");
      }
    });
  }

  function setThemeActionStatus(message, isError = false) {
    if (!themeActionStatus) return;
    themeActionStatus.classList.remove("hidden", "ok", "error");
    if (!message) {
      themeActionStatus.classList.add("hidden");
      themeActionStatus.textContent = "";
      return;
    }
    themeActionStatus.classList.add(isError ? "error" : "ok");
    themeActionStatus.textContent = message;
  }

  function syncCustomThemeHexLabels() {
    if (customThemeBg && customThemeBgHex) customThemeBgHex.textContent = customThemeBg.value.toUpperCase();
    if (customThemeText && customThemeTextHex) customThemeTextHex.textContent = customThemeText.value.toUpperCase();
    if (customThemeUserBg && customThemeUserBgHex) customThemeUserBgHex.textContent = customThemeUserBg.value.toUpperCase();
    if (customThemeUserText && customThemeUserTextHex) customThemeUserTextHex.textContent = customThemeUserText.value.toUpperCase();
    if (customThemeAsstBg && customThemeAsstBgHex) customThemeAsstBgHex.textContent = customThemeAsstBg.value.toUpperCase();
    if (customThemeAsstText && customThemeAsstTextHex) customThemeAsstTextHex.textContent = customThemeAsstText.value.toUpperCase();
  }

  function getActiveThemeSeedColors() {
    const builtin = BUILTIN_THEMES.find((t) => t.id === currentTheme);
    if (builtin) {
      return {
        bg: builtin.bg,
        text: builtin.text,
        userBg: builtin.accent,
        userText: builtin.userText,
        asstBg: builtin.assistant,
        asstText: builtin.asstText,
      };
    }
    if (currentTheme && currentTheme.startsWith("custom:")) {
      const cid = currentTheme.slice("custom:".length);
      const ct = currentCustomThemes.find((t) => t.id === cid);
      if (ct) {
        const userBg = ct.user_bubble_color || ct.accent_color;
        const userText = ct.user_bubble_text_color
          || (relativeLuminance(hexToRgb(userBg)) > 0.56 ? "#1E1D1B" : "#FAF8F4");
        return {
          bg: ct.bg_color,
          text: ct.text_color,
          userBg,
          userText,
          asstBg: ct.assistant_bubble_color,
          asstText: ct.assistant_bubble_text_color || ct.text_color,
        };
      }
    }
    return {
      bg: "#F6F3EC",
      text: "#2B2825",
      userBg: "#446A9E",
      userText: "#FAF8F4",
      asstBg: "#EAE4D9",
      asstText: "#2B2825",
    };
  }

  function openCustomThemeForm(editTarget = null) {
    if (!customThemeForm) return;
    if (editTarget) {
      editingCustomThemeId = editTarget.id;
      const userBg = editTarget.user_bubble_color || editTarget.accent_color;
      const userText = editTarget.user_bubble_text_color
        || (relativeLuminance(hexToRgb(userBg)) > 0.56 ? "#1E1D1B" : "#FAF8F4");
      if (customThemeFormTitle) {
        customThemeFormTitle.textContent = `'${editTarget.name}' 테마 수정 (색상 선택 시 실시간 미리보기)`;
      }
      if (btnSaveCustomTheme) btnSaveCustomTheme.textContent = "수정 및 적용";
      if (customThemeName) customThemeName.value = editTarget.name;
      if (customThemeBg) customThemeBg.value = editTarget.bg_color;
      if (customThemeText) customThemeText.value = editTarget.text_color;
      if (customThemeUserBg) customThemeUserBg.value = userBg;
      if (customThemeUserText) customThemeUserText.value = userText;
      if (customThemeAsstBg) customThemeAsstBg.value = editTarget.assistant_bubble_color;
      if (customThemeAsstText) customThemeAsstText.value = editTarget.assistant_bubble_text_color || editTarget.text_color;
      applyCustomThemePreview(editTarget);
    } else {
      editingCustomThemeId = null;
      const seed = getActiveThemeSeedColors();
      if (customThemeFormTitle) {
        customThemeFormTitle.textContent = "새 사용자 테마 만들기 (색상 선택 시 실시간 미리보기)";
      }
      if (btnSaveCustomTheme) btnSaveCustomTheme.textContent = "등록 및 적용";
      if (customThemeName) customThemeName.value = "";
      if (customThemeBg) customThemeBg.value = seed.bg;
      if (customThemeText) customThemeText.value = seed.text;
      if (customThemeUserBg) customThemeUserBg.value = seed.userBg;
      if (customThemeUserText) customThemeUserText.value = seed.userText;
      if (customThemeAsstBg) customThemeAsstBg.value = seed.asstBg;
      if (customThemeAsstText) customThemeAsstText.value = seed.asstText;
    }
    syncCustomThemeHexLabels();
    customThemeForm.classList.remove("hidden");
    const modalBody = settingsModal ? settingsModal.querySelector(".settings-modal-body") : null;
    if (modalBody) modalBody.scrollTop = 0;
    if (customThemeName) customThemeName.focus();
  }

  async function commitCustomThemeFromForm() {
    const isEditing = Boolean(editingCustomThemeId);
    const existing = isEditing
      ? currentCustomThemes.find((t) => t.id === editingCustomThemeId)
      : null;
    const name = (customThemeName ? customThemeName.value.trim() : "") || "내 테마";
    const userBg = (customThemeUserBg ? customThemeUserBg.value : "#446A9E").toUpperCase();
    const themePayload = {
      id: existing ? existing.id : `theme-${Date.now()}`,
      name,
      author: existing ? (existing.author || "") : "",
      description: existing ? (existing.description || "") : "",
      bg_color: (customThemeBg ? customThemeBg.value : "#F6F3EC").toUpperCase(),
      text_color: (customThemeText ? customThemeText.value : "#2B2825").toUpperCase(),
      accent_color: userBg,
      assistant_bubble_color: (customThemeAsstBg ? customThemeAsstBg.value : "#EAE4D9").toUpperCase(),
      user_bubble_color: userBg,
      user_bubble_text_color: (customThemeUserText ? customThemeUserText.value : "#FAF8F4").toUpperCase(),
      assistant_bubble_text_color: (customThemeAsstText ? customThemeAsstText.value : "#2B2825").toUpperCase(),
      input_bg_color: existing ? (existing.input_bg_color || null) : null,
      border_color: existing ? (existing.border_color || null) : null,
      muted_text_color: existing ? (existing.muted_text_color || null) : null,
      panel_opacity: existing && Number.isFinite(existing.panel_opacity) ? existing.panel_opacity : 0.96,
      bubble_radius: existing && Number.isFinite(existing.bubble_radius) ? existing.bubble_radius : 13.0,
      font_size: existing && Number.isFinite(existing.font_size) ? existing.font_size : 12.5,
    };

    const res = await invoke("save_custom_theme", { customTheme: themePayload });
    currentCustomThemes = res.custom_themes || [];
    if (config) {
      config.custom_themes = currentCustomThemes;
      config.theme = res.theme;
    }
    closeCustomThemeForm(false);
    renderThemePickerGrid();
    applyThemeVisual(res.theme);
    const verb = isEditing ? "수정 및 적용" : "등록 및 적용";
    setThemeActionStatus(`✓ '${name}' 테마가 ${verb}되었습니다.`);
    setTemporaryStatus(`🎨 테마 ${verb}: ${name}`, 3000);
    return res;
  }

  function closeCustomThemeForm(restoreSavedTheme = true) {
    editingCustomThemeId = null;
    if (customThemeForm) customThemeForm.classList.add("hidden");
    if (restoreSavedTheme) applyThemeVisual(currentTheme);
  }

  function renderThemePickerGrid() {
    if (!themePickerGrid) return;
    themePickerGrid.innerHTML = "";

    for (const t of BUILTIN_THEMES) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "theme-card";
      btn.dataset.themeId = t.id;
      btn.innerHTML = `
        <span class="theme-swatch" style="background:${t.bg}; border-color:${t.border};">
          <span class="theme-swatch-dot" style="background:${t.accent};"></span>
        </span>
        <span class="theme-card-meta">
          <span class="theme-card-name"></span>
          <span class="theme-card-desc"></span>
        </span>
      `;
      btn.querySelector(".theme-card-name").textContent = t.name;
      btn.querySelector(".theme-card-desc").textContent = t.desc;
      btn.addEventListener("click", () => {
        closeCustomThemeForm(false);
        selectThemeImmediately(t.id);
      });
      themePickerGrid.appendChild(btn);
    }

    for (const ct of currentCustomThemes) {
      const fullId = `custom:${ct.id}`;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "theme-card";
      btn.dataset.themeId = fullId;
      btn.innerHTML = `
        <span class="theme-swatch" style="background:${ct.bg_color}; border-color:${ct.assistant_bubble_color};">
          <span class="theme-swatch-dot" style="background:${ct.user_bubble_color || ct.accent_color};"></span>
        </span>
        <span class="theme-card-meta">
          <span class="theme-card-name"></span>
          <span class="theme-card-desc"></span>
        </span>
      `;
      btn.querySelector(".theme-card-name").textContent = ct.name;
      btn.querySelector(".theme-card-desc").textContent = ct.author
        ? `by ${ct.author}`
        : (ct.description || "사용자 테마");

      const actions = document.createElement("span");
      actions.className = "theme-card-actions";

      const editBtn = document.createElement("span");
      editBtn.className = "theme-card-edit";
      editBtn.title = "사용자 테마 수정";
      editBtn.textContent = "✎";
      editBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        openCustomThemeForm(ct);
      });
      actions.appendChild(editBtn);

      const delBtn = document.createElement("span");
      delBtn.className = "theme-card-del";
      delBtn.title = "사용자 테마 삭제";
      delBtn.textContent = "✕";
      delBtn.addEventListener("click", async (e) => {
        e.stopPropagation();
        try {
          if (editingCustomThemeId === ct.id) {
            closeCustomThemeForm(false);
          }
          const res = await invoke("delete_custom_theme", { id: ct.id });
          currentCustomThemes = res.custom_themes || [];
          if (config) {
            config.custom_themes = currentCustomThemes;
            config.theme = res.theme;
          }
          renderThemePickerGrid();
          applyThemeVisual(res.theme);
          setThemeActionStatus(`'${ct.name}' 테마를 삭제했습니다.`);
        } catch (err) {
          setThemeActionStatus(`테마 삭제 실패: ${err}`, true);
        }
      });
      actions.appendChild(delBtn);
      btn.appendChild(actions);

      btn.addEventListener("click", () => {
        closeCustomThemeForm(false);
        selectThemeImmediately(fullId);
      });
      themePickerGrid.appendChild(btn);
    }

    updateActiveThemeCardHighlight();
  }

  async function selectThemeImmediately(themeId) {
    const appliedLocal = applyThemeVisual(themeId);
    try {
      const applied = await invoke("set_theme", { theme: appliedLocal });
      applyThemeVisual(applied);
      if (config) config.theme = applied;
      const label = getThemeDisplayName(applied);
      setThemeActionStatus(`✓ '${label}' 테마가 즉시 적용되었습니다.`);
      setTemporaryStatus(`🎨 테마 적용: ${label}`, 2500);
    } catch (err) {
      setThemeActionStatus(`테마 적용 실패: ${err}`, true);
    }
  }

  function clampRange(val, minVal, maxVal, fallbackVal) {
    const parsed = Number.parseFloat(val);
    if (!Number.isFinite(parsed)) return fallbackVal;
    return Math.round(Math.min(maxVal, Math.max(minVal, parsed)) * 100) / 100;
  }

  function clampTemperature(val) {
    return clampRange(val, 0.0, 2.0, 0.7);
  }

  function clampTopP(val) {
    return clampRange(val, 0.05, 1.0, 0.9);
  }

  function clampMinP(val) {
    return clampRange(val, 0.0, 0.5, 0.05);
  }

  function showSamplingAppliedBadge(applied) {
    if (!samplingAppliedBadge) return;
    samplingAppliedBadge.textContent = `✓ 즉시 적용 (T ${applied.temperature.toFixed(2)} · P ${applied.top_p.toFixed(2)} · M ${applied.min_p.toFixed(2)})`;
    samplingAppliedBadge.classList.add("visible");
    if (samplingBadgeTimer) clearTimeout(samplingBadgeTimer);
    samplingBadgeTimer = setTimeout(() => {
      samplingAppliedBadge.classList.remove("visible");
    }, 2400);
  }

  async function applySamplingImmediately() {
    const temperature = clampTemperature(cfgTemperatureNum ? cfgTemperatureNum.value : 0.7);
    const topP = clampTopP(cfgTopPNum ? cfgTopPNum.value : 0.9);
    const minP = clampMinP(cfgMinPNum ? cfgMinPNum.value : 0.05);
    try {
      const applied = await invoke("set_sampling_params", {
        temperature,
        topP,
        minP,
      });
      if (config) {
        config.temperature = applied.temperature;
        config.top_p = applied.top_p;
        config.min_p = applied.min_p;
      }
      if (cfgTemperatureRange) cfgTemperatureRange.value = applied.temperature.toFixed(2);
      if (cfgTopPRange) cfgTopPRange.value = applied.top_p.toFixed(2);
      if (cfgMinPRange) cfgMinPRange.value = applied.min_p.toFixed(2);
      showSamplingAppliedBadge(applied);
    } catch (err) {
      console.error("Failed to apply sampling params immediately:", err);
    }
  }

  function scheduleSamplingApply(delayMs = 150) {
    if (samplingDebounceTimer) clearTimeout(samplingDebounceTimer);
    samplingDebounceTimer = setTimeout(() => {
      samplingDebounceTimer = null;
      applySamplingImmediately();
    }, delayMs);
  }

  function setStorageDbStatus(message, isError = false) {
    if (!storageDbStatus) return;
    storageDbStatus.classList.remove("hidden", "ok", "error");
    if (!message) {
      storageDbStatus.classList.add("hidden");
      storageDbStatus.textContent = "";
      return;
    }
    storageDbStatus.classList.add(isError ? "error" : "ok");
    storageDbStatus.textContent = message;
  }

  function updateStorageFieldsVisibility() {
    if (!storagePostgresFields) return;
    const isPg = Boolean(radioStoragePostgres && radioStoragePostgres.checked);
    storagePostgresFields.classList.toggle("hidden", !isPg);
  }

  function getSelectedWebhookTransport() {
    return radioWebhookPostgres && radioWebhookPostgres.checked ? "postgres" : "http";
  }

  function updateWebhookFieldsVisibility() {
    if (!webhookFields || !cfgWebhookEnabled) return;
    if (cfgWebhookEnabled.checked) {
      webhookFields.classList.remove("hidden");
    } else {
      webhookFields.classList.add("hidden");
    }
    const isPg = getSelectedWebhookTransport() === "postgres";
    if (webhookHttpFields) webhookHttpFields.classList.toggle("hidden", isPg);
    if (webhookPostgresFields) webhookPostgresFields.classList.toggle("hidden", !isPg);
    if (webhookDbUrlRow && cfgWebhookUseAppDb) {
      webhookDbUrlRow.classList.toggle("hidden", cfgWebhookUseAppDb.checked);
    }
  }

  function setWebhookConfigStatus(message, isError = false) {
    if (!webhookConfigStatus) return;
    webhookConfigStatus.classList.remove("hidden", "ok", "error");
    if (!message) {
      webhookConfigStatus.classList.add("hidden");
      webhookConfigStatus.textContent = "";
      return;
    }
    webhookConfigStatus.classList.add(isError ? "error" : "ok");
    webhookConfigStatus.textContent = message;
  }

  async function saveWebhookConfigImmediately(statusMsg = null) {
    const enabled = Boolean(cfgWebhookEnabled && cfgWebhookEnabled.checked);
    const transport = getSelectedWebhookTransport();
    const useAppDb = Boolean(cfgWebhookUseAppDb && cfgWebhookUseAppDb.checked);
    const endpointUrl = cfgWebhookUrl ? cfgWebhookUrl.value.trim() : "";
    const databaseUrl = cfgWebhookDbUrl ? cfgWebhookDbUrl.value.trim() : "";
    const visibility = cfgWebhookVisibility ? cfgWebhookVisibility.value : "private";
    const tonePrompt = cfgWebhookTonePrompt ? cfgWebhookTonePrompt.value.trim() : "";
    try {
      const updated = await invoke("set_webhook_config", {
        enabled,
        endpointUrl,
        visibility,
        tonePrompt,
        transport,
        useAppDb,
        databaseUrl,
      });
      if (config) config.webhook = updated;
      if (!enabled) {
        pendingWebhookCandidate = null;
        if (webhookCaptureBar) webhookCaptureBar.classList.add("hidden");
      }
      if (statusMsg) setWebhookConfigStatus(statusMsg);
    } catch (err) {
      setWebhookConfigStatus(`외부 연동 설정 저장 실패: ${err}`, true);
    }
  }

  function refreshWebhookVisibilityButton() {
    if (!btnWebhookVisibility || !pendingWebhookCandidate) return;
    const isPublic = pendingWebhookCandidate.visibility === "public";
    btnWebhookVisibility.textContent = isPublic ? "🌐공개" : "🔒비공개";
    btnWebhookVisibility.classList.toggle("is-public", isPublic);
    btnWebhookVisibility.title = isPublic
      ? "현재: public (프로젝트명·고유명사 노출 허용 · 클릭해 비공개로 전환)"
      : "현재: private (익명화 · 클릭해 공개로 전환)";
  }

  function showWebhookCaptureBanner(candidate) {
    if (!candidate || !webhookCaptureBar || !webhookCaptureText) return;
    pendingWebhookCandidate = {
      ...candidate,
      visibility: candidate.visibility === "public" ? "public" : "private",
    };
    const msgCount = Array.isArray(candidate.messages) ? candidate.messages.length : 0;
    webhookCaptureText.textContent = `${candidate.reason} (${msgCount}메시지)`;
    webhookCaptureText.title = `[${candidate.category}] ${candidate.reason}`;
    refreshWebhookVisibilityButton();
    webhookCaptureBar.classList.remove("hidden");
  }

  function hideWebhookCaptureBanner() {
    pendingWebhookCandidate = null;
    if (webhookCaptureBar) webhookCaptureBar.classList.add("hidden");
  }

  function renderBackupInfo(info, customMessage = null, isError = false) {
    if (info) {
      hasBackup = Boolean(info.has_backup);
      lastBackupDate = info.last_backup_date || null;
      if (config) config.backup_dir = info.custom_backup_dir || "";
      if (cfgBackupDir) {
        cfgBackupDir.value = info.backup_dir || "";
        cfgBackupDir.title = info.backup_dir || "";
      }
      if (!isThinking && !statusResetTimer) {
        statusLabel.textContent = getDefaultStatusText();
      }
    }

    if (!backupInfoStatus) return;
    backupInfoStatus.classList.remove("ok", "error");

    if (isError) {
      backupInfoStatus.classList.add("error");
      backupInfoStatus.textContent = customMessage || "백업 폴더 설정 오류";
      return;
    }

    const prefix = customMessage ? `${customMessage} · ` : "";
    if (info && info.has_backup) {
      backupInfoStatus.classList.add("ok");
      const dateText = info.last_backup_date
        ? `마지막 백업일(${info.last_backup_date})`
        : "백업됨";
      backupInfoStatus.textContent = `${prefix}${dateText} · 파일 ${info.backup_count}개`;
    } else if (info) {
      if (customMessage) backupInfoStatus.classList.add("ok");
      backupInfoStatus.textContent = `${prefix}이 폴더에 저장된 백업 파일이 아직 없습니다.`;
    } else if (customMessage) {
      backupInfoStatus.classList.add("ok");
      backupInfoStatus.textContent = customMessage;
    }
  }

  function renderMusicLibraryStatus(status, customMessage = null, isError = false) {
    if (!musicSyncStatus) return;
    musicSyncStatus.classList.remove("error", "ok");

    if (isError) {
      musicSyncStatus.classList.add("error");
      musicSyncStatus.textContent = customMessage || "Apple Music 동기화 실패";
      return;
    }

    if (status && status.synced) {
      musicSyncStatus.classList.add("ok");
      const prefix = customMessage ? `${customMessage} · ` : "";
      musicSyncStatus.textContent = `${prefix}마지막 동기화: ${status.synced_at || "-"} · 즐겨찾기 ${status.favorite_count}곡 · 플레이리스트 ${status.playlist_count}개`;
      if (btnClearAppleMusic) btnClearAppleMusic.classList.remove("hidden");

      if (musicSyncPlaylists) {
        musicSyncPlaylists.innerHTML = "";
        const names = status.playlist_names || [];
        if (names.length > 0) {
          for (const name of names.slice(0, 10)) {
            const tag = document.createElement("span");
            tag.className = "music-pl-tag";
            tag.textContent = name;
            musicSyncPlaylists.appendChild(tag);
          }
          if (names.length > 10) {
            const more = document.createElement("span");
            more.className = "music-pl-tag";
            more.textContent = `+${names.length - 10}개`;
            musicSyncPlaylists.appendChild(more);
          }
          musicSyncPlaylists.classList.remove("hidden");
        } else {
          musicSyncPlaylists.classList.add("hidden");
        }
      }
    } else {
      musicSyncStatus.textContent = customMessage || "동기화된 보관함이 없습니다.";
      if (btnClearAppleMusic) btnClearAppleMusic.classList.add("hidden");
      if (musicSyncPlaylists) {
        musicSyncPlaylists.innerHTML = "";
        musicSyncPlaylists.classList.add("hidden");
      }
    }
  }

  function updateProviderSectionVisibility() {
    if (settingSectionGemini) settingSectionGemini.classList.add("hidden");
    if (settingSectionOpenai) settingSectionOpenai.classList.add("hidden");
    if (settingSectionClaude) settingSectionClaude.classList.add("hidden");
    if (settingSectionLocal) settingSectionLocal.classList.add("hidden");

    if (radioOpenai && radioOpenai.checked) {
      if (settingSectionOpenai) settingSectionOpenai.classList.remove("hidden");
    } else if (radioClaude && radioClaude.checked) {
      if (settingSectionClaude) settingSectionClaude.classList.remove("hidden");
    } else if (radioLocal && radioLocal.checked) {
      if (settingSectionLocal) settingSectionLocal.classList.remove("hidden");
    } else {
      if (settingSectionGemini) settingSectionGemini.classList.remove("hidden");
    }
  }

  function renderLocalPresetOptions(selectedVal = "mlx") {
    localPresetSelect.innerHTML = "";

    // Built-in presets
    for (const [key, item] of Object.entries(BUILTIN_LOCAL_PRESETS)) {
      const opt = document.createElement("option");
      opt.value = key;
      opt.textContent = item.name;
      localPresetSelect.appendChild(opt);
    }

    // Custom presets
    if (currentCustomPresets && currentCustomPresets.length > 0) {
      const group = document.createElement("optgroup");
      group.label = "사용자 등록 LLM";
      for (const cp of currentCustomPresets) {
        const opt = document.createElement("option");
        opt.value = `custom:${cp.id}`;
        opt.textContent = `★ ${cp.name}`;
        group.appendChild(opt);
      }
      localPresetSelect.appendChild(group);
    }

    localPresetSelect.value = selectedVal;

    // Show delete button only if custom preset is selected
    if (selectedVal.startsWith("custom:")) {
      btnDelCustomPreset.classList.remove("hidden");
    } else {
      btnDelCustomPreset.classList.add("hidden");
    }
  }

  async function openSettingsModal() {
    try {
      const data = await invoke("get_settings");
      const prov = data.active_provider || "gemini";
      if (prov === "openai") {
        if (radioOpenai) radioOpenai.checked = true;
      } else if (prov === "claude") {
        if (radioClaude) radioClaude.checked = true;
      } else if (prov === "local") {
        if (radioLocal) radioLocal.checked = true;
      } else {
        if (radioGemini) radioGemini.checked = true;
      }
      updateProviderSectionVisibility();

      // Theme
      currentCustomThemes = data.custom_themes || [];
      renderThemePickerGrid();
      applyThemeVisual(data.theme || "warm-paper");
      closeCustomThemeForm(false);
      setThemeActionStatus("");

      // Sampling params (Temperature / Top-P / Min-P)
      const tempVal = clampTemperature(data.temperature ?? 0.7);
      const topPVal = clampTopP(data.top_p ?? 0.9);
      const minPVal = clampMinP(data.min_p ?? 0.05);
      if (cfgTemperatureRange) cfgTemperatureRange.value = tempVal.toFixed(2);
      if (cfgTemperatureNum) cfgTemperatureNum.value = tempVal.toFixed(2);
      if (cfgTopPRange) cfgTopPRange.value = topPVal.toFixed(2);
      if (cfgTopPNum) cfgTopPNum.value = topPVal.toFixed(2);
      if (cfgMinPRange) cfgMinPRange.value = minPVal.toFixed(2);
      if (cfgMinPNum) cfgMinPNum.value = minPVal.toFixed(2);
      if (samplingAppliedBadge) {
        samplingAppliedBadge.classList.remove("visible");
        samplingAppliedBadge.textContent = "";
      }

      // Apple Music manual sync status
      try {
        const musicStatus = await invoke("get_music_library_status");
        renderMusicLibraryStatus(musicStatus);
      } catch (e) {
        renderMusicLibraryStatus(null);
      }

      // Backup directory & status
      try {
        const backupInfo = await invoke("get_backup_info");
        renderBackupInfo(backupInfo);
      } catch (e) {
        renderBackupInfo(null, "백업 정보를 불러오지 못했습니다.", true);
      }

      // Storage mode (JSON / PostgreSQL)
      const isPgStorage = data.storage_mode === "postgres";
      if (radioStoragePostgres) radioStoragePostgres.checked = isPgStorage;
      if (radioStorageJson) radioStorageJson.checked = !isPgStorage;
      if (cfgDtokDbUrl) {
        cfgDtokDbUrl.value = data.dtok_database_url || "";
        cfgDtokDbUrl.type = "password";
      }
      if (toggleDtokDbUrlVisibility) toggleDtokDbUrlVisibility.textContent = "👁";
      updateStorageFieldsVisibility();
      setStorageDbStatus("");

      // External webhook settings
      if (cfgWebhookEnabled) cfgWebhookEnabled.checked = Boolean(data.webhook_enabled);
      const isPgWebhook = data.webhook_transport === "postgres";
      if (radioWebhookPostgres) radioWebhookPostgres.checked = isPgWebhook;
      if (radioWebhookHttp) radioWebhookHttp.checked = !isPgWebhook;
      if (cfgWebhookUseAppDb) cfgWebhookUseAppDb.checked = Boolean(data.webhook_use_app_db);
      if (cfgWebhookUrl) cfgWebhookUrl.value = data.webhook_endpoint_url || "";
      if (cfgWebhookDbUrl) {
        cfgWebhookDbUrl.value = data.webhook_database_url || "";
        cfgWebhookDbUrl.type = "password";
      }
      if (toggleWebhookDbUrlVisibility) toggleWebhookDbUrlVisibility.textContent = "👁";
      if (cfgWebhookVisibility) cfgWebhookVisibility.value = data.webhook_visibility || "private";
      if (cfgWebhookTonePrompt) cfgWebhookTonePrompt.value = data.webhook_tone_prompt || "";
      updateWebhookFieldsVisibility();
      setWebhookConfigStatus("");

      // Gemini
      cfgGeminiKey.value = data.gemini_api_key || "";
      cfgGeminiKey.type = "password";
      if (toggleGeminiKeyVisibility) toggleGeminiKeyVisibility.textContent = "👁";
      cfgCloudPrimary.value = data.cloud_primary_model || "gemini-3.5-flash-lite";
      cfgCloudFallback.value = data.cloud_fallback_model || "gemini-3.5-flash";
      cfgCloudUrl.value = data.cloud_api_url || "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";

      // OpenAI
      if (cfgOpenaiKey) {
        cfgOpenaiKey.value = data.openai_api_key || "";
        cfgOpenaiKey.type = "password";
        if (toggleOpenaiKeyVisibility) toggleOpenaiKeyVisibility.textContent = "👁";
      }
      if (cfgOpenaiModel) cfgOpenaiModel.value = data.openai_model || "gpt-4o-mini";
      if (cfgOpenaiUrl) cfgOpenaiUrl.value = data.openai_api_url || "https://api.openai.com/v1/chat/completions";

      // Claude
      if (cfgClaudeKey) {
        cfgClaudeKey.value = data.claude_api_key || "";
        cfgClaudeKey.type = "password";
        if (toggleClaudeKeyVisibility) toggleClaudeKeyVisibility.textContent = "👁";
      }
      if (cfgClaudeModel) cfgClaudeModel.value = data.claude_model || "claude-3-5-haiku-20241022";
      if (cfgClaudeUrl) cfgClaudeUrl.value = data.claude_api_url || "https://api.anthropic.com/v1/messages";

      // Local
      currentCustomPresets = data.custom_presets || [];
      renderLocalPresetOptions(data.local_preset || "mlx");

      cfgLocalUrl.value = data.local_api_url || "http://localhost:8080/v1/chat/completions";
      cfgLocalModel.value = data.local_model || "mlx-community/gemma-4-31b-6bit";
      cfgLocalKey.value = data.local_api_key || "not-needed";
      customPresetForm.classList.add("hidden");

      settingsModal.classList.remove("hidden");
    } catch (err) {
      console.error("Failed to load settings:", err);
    }
  }

  function closeSettingsModal() {
    settingsModal.classList.add("hidden");
    customPresetForm.classList.add("hidden");
    if (customThemeForm && !customThemeForm.classList.contains("hidden")) {
      closeCustomThemeForm(true);
    }
  }

  async function saveSettingsFromModal() {
    if (customThemeForm && !customThemeForm.classList.contains("hidden")) {
      try {
        await commitCustomThemeFromForm();
      } catch (err) {
        setThemeActionStatus(`사용자 테마 저장 실패: ${err}`, true);
        return;
      }
    }

    let activeProvider = "gemini";
    if (radioOpenai && radioOpenai.checked) {
      activeProvider = "openai";
    } else if (radioClaude && radioClaude.checked) {
      activeProvider = "claude";
    } else if (radioLocal && radioLocal.checked) {
      activeProvider = "local";
    }

    const payload = {
      active_provider: activeProvider,
      theme: currentTheme || "warm-paper",
      custom_themes: currentCustomThemes,
      backup_dir: cfgBackupDir ? cfgBackupDir.value.trim() : (config?.backup_dir || ""),
      storage_mode: radioStoragePostgres && radioStoragePostgres.checked ? "postgres" : "json",
      dtok_database_url: cfgDtokDbUrl ? cfgDtokDbUrl.value.trim() : "",
      webhook_enabled: Boolean(cfgWebhookEnabled && cfgWebhookEnabled.checked),
      webhook_transport: getSelectedWebhookTransport(),
      webhook_use_app_db: Boolean(cfgWebhookUseAppDb && cfgWebhookUseAppDb.checked),
      webhook_endpoint_url: cfgWebhookUrl ? cfgWebhookUrl.value.trim() : "",
      webhook_database_url: cfgWebhookDbUrl ? cfgWebhookDbUrl.value.trim() : "",
      webhook_visibility: cfgWebhookVisibility ? cfgWebhookVisibility.value : "private",
      webhook_tone_prompt: cfgWebhookTonePrompt ? cfgWebhookTonePrompt.value.trim() : "",
      temperature: cfgTemperatureNum ? clampTemperature(cfgTemperatureNum.value) : 0.7,
      top_p: cfgTopPNum ? clampTopP(cfgTopPNum.value) : 0.9,
      min_p: cfgMinPNum ? clampMinP(cfgMinPNum.value) : 0.05,
      cloud_api_url: cfgCloudUrl.value.trim() || "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
      cloud_primary_model: cfgCloudPrimary.value.trim() || "gemini-3.5-flash-lite",
      cloud_fallback_model: cfgCloudFallback.value.trim() || "gemini-3.5-flash",
      gemini_api_key: cfgGeminiKey.value.trim(),

      openai_api_url: (cfgOpenaiUrl ? cfgOpenaiUrl.value.trim() : "") || "https://api.openai.com/v1/chat/completions",
      openai_model: (cfgOpenaiModel ? cfgOpenaiModel.value.trim() : "") || "gpt-4o-mini",
      openai_api_key: cfgOpenaiKey ? cfgOpenaiKey.value.trim() : "",

      claude_api_url: (cfgClaudeUrl ? cfgClaudeUrl.value.trim() : "") || "https://api.anthropic.com/v1/messages",
      claude_model: (cfgClaudeModel ? cfgClaudeModel.value.trim() : "") || "claude-3-5-haiku-20241022",
      claude_api_key: cfgClaudeKey ? cfgClaudeKey.value.trim() : "",

      local_preset: localPresetSelect.value || "mlx",
      local_api_url: cfgLocalUrl.value.trim() || "http://localhost:8080/v1/chat/completions",
      local_model: cfgLocalModel.value.trim() || "mlx-community/gemma-4-31b-6bit",
      local_api_key: cfgLocalKey.value.trim() || "not-needed",
      custom_presets: currentCustomPresets,
    };

    const prevProvider = config?.active_provider;
    try {
      const updatedCfg = await invoke("save_settings", { settings: payload });
      config = updatedCfg;
      refreshProviderButton();
      if (isThinking && prevProvider !== updatedCfg.active_provider) {
        cancelActiveTurn("엔진을 변경하여 이전 요청을 중단했습니다.", true, false);
      }
      try {
        const latestBackup = await invoke("get_backup_info");
        renderBackupInfo(latestBackup);
      } catch (_) {}
      closeSettingsModal();
      setTemporaryStatus("설정이 저장 및 즉시 적용되었습니다", 3500);
    } catch (err) {
      console.error("Failed to save settings:", err);
    }
  }

  function renderEmojiGrid(filterKeyword = "") {
    emojiGrid.innerHTML = "";
    const cleanFilter = filterKeyword.trim().toLowerCase();

    const filtered = allEmojis.filter((e) => {
      if (!cleanFilter) return true;
      return e.name.toLowerCase().includes(cleanFilter);
    });

    for (const item of filtered) {
      const el = document.createElement("div");
      el.className = "emoji-item";
      el.title = item.name;
      el.innerHTML = `
        <img src="${item.data_url}" alt="${item.name}" />
        <span class="emoji-item-name">${item.name}</span>
      `;

      el.addEventListener("click", async () => {
        if (!activeModalTarget) return;
        const { reply, timestamp, rowElem } = activeModalTarget;
        const newEmotion = item.name;

        try {
          await invoke("update_message_emotion", {
            reply,
            timestamp,
            newEmotion,
          });

          // Update memory item
          const matchMsg = renderedMessages.find((m) => m.content === reply && m.timestamp === timestamp);
          if (matchMsg) {
            matchMsg.emotion = newEmotion;
          }

          // Update message avatar on the fly
          if (activeModalTarget.avatarImg) {
            activeModalTarget.avatarImg.src = item.data_url;
            activeModalTarget.avatarImg.alt = newEmotion;
          }
          if (activeModalTarget.avatarDiv) {
            activeModalTarget.avatarDiv.title = `루아 표정: ${newEmotion} (우클릭하여 교정)`;
          }

          // If this was the last assistant message, also update avatar
          const lastAssistant = [...renderedMessages].reverse().find((m) => m.role === "assistant");
          if (lastAssistant && lastAssistant.content === reply) {
            setEmotion(newEmotion);
          }

          setTemporaryStatus(`이모지가 '${newEmotion}'(으)로 교정되었습니다`);
        } catch (err) {
          console.error("Failed to update emoji:", err);
        }

        closeEmojiPickerModal();
      });

      emojiGrid.appendChild(el);
    }
  }

  function clearPendingBubble() {
    if (pendingElapsedTimer) {
      clearInterval(pendingElapsedTimer);
      pendingElapsedTimer = null;
    }
    if (pendingBubbleEl && pendingBubbleEl.parentNode) {
      pendingBubbleEl.parentNode.removeChild(pendingBubbleEl);
    }
    pendingBubbleEl = null;
  }

  function startPendingTurn(customLabel = null, emotionOverride = "thinking_face") {
    clearPendingBubble();
    const seq = ++pendingRequestSeq;
    isThinking = true;
    pendingStatusPrefix = customLabel || getProviderWaitLabel(config?.active_provider);
    pendingStartedAt = Date.now();

    const initialText = `${pendingStatusPrefix} · 0s`;
    if (!isTempStatusActive) {
      statusLabel.textContent = initialText;
    }
    setEmotion(emotionOverride, false);
    showBubble(`${pendingStatusPrefix}...`, 0);

    // UI-only placeholder bubble (not added to renderedMessages or lastRenderedRole)
    const row = document.createElement("div");
    row.className = "msg-row role-assistant pending-row";
    if (lastRenderedRole && lastRenderedRole !== "assistant") {
      row.classList.add("spacing-top");
    }

    const avatarDiv = document.createElement("div");
    avatarDiv.className = "msg-avatar pending-avatar";
    const avatarImg = document.createElement("img");
    avatarImg.src = emojiMap.get(emotionOverride) || emojiMap.get("thinking_face") || emojiMap.get("grinning_face") || allEmojis[0]?.data_url || "";
    avatarImg.alt = emotionOverride;
    avatarDiv.appendChild(avatarImg);

    const bubble = document.createElement("div");
    bubble.className = "bubble bubble-pending";

    const dots = document.createElement("span");
    dots.className = "typing-dots";
    dots.setAttribute("aria-hidden", "true");
    dots.innerHTML = "<span></span><span></span><span></span>";

    const labelSpan = document.createElement("span");
    labelSpan.className = "pending-label-text";
    labelSpan.textContent = initialText;

    bubble.appendChild(dots);
    bubble.appendChild(labelSpan);

    const meta = document.createElement("div");
    meta.className = "msg-meta pending-meta";

    const stopBtn = document.createElement("button");
    stopBtn.type = "button";
    stopBtn.className = "btn-stop-request";
    stopBtn.textContent = "중단";
    stopBtn.title = "진행 중인 응답 요청 중단";
    stopBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      cancelActiveTurn("요청을 중단했어요.");
    });

    meta.appendChild(stopBtn);
    row.appendChild(avatarDiv);
    row.appendChild(bubble);
    row.appendChild(meta);

    msgContainer.appendChild(row);
    pendingBubbleEl = row;
    scrollToBottom();

    pendingElapsedTimer = setInterval(() => {
      if (seq !== pendingRequestSeq) {
        clearPendingBubble();
        return;
      }
      const textNow = formatPendingStatusText();
      labelSpan.textContent = textNow;
      if (!isTempStatusActive) {
        statusLabel.textContent = textNow;
      }
      bubbleText.textContent = textNow;
    }, 1000);

    return seq;
  }

  function finishPendingTurn(seq, restoreStatus = false) {
    if (seq !== pendingRequestSeq) return;
    clearPendingBubble();
    isThinking = false;
    if (restoreStatus && !isTempStatusActive) {
      statusLabel.textContent = getDefaultStatusText();
    }
  }

  function cancelActiveTurn(noticeText = "요청을 중단했어요.", addNotice = true, sendBackendCancel = true) {
    if (!isThinking && !pendingBubbleEl) return false;
    pendingRequestSeq += 1;
    clearPendingBubble();
    isThinking = false;
    setEmotion(currentEmotion, false);
    if (sendBackendCancel) {
      invoke("cancel_active_chat_request").catch(() => {});
    }
    if (noticeText) {
      setTemporaryStatus(noticeText, 3000);
      showBubble(noticeText, 2500);
      if (addNotice) {
        appendSystemNotice(noticeText);
      }
    }
    return true;
  }

  // Sending Messages
  async function sendMessage(text) {
    const clean = text.trim();
    if (!clean || isThinking) return;

    chatInput.value = "";
    chatInput.style.height = "36px";
    floatInput.value = "";

    const now = new Date();
    const pad = (n) => String(n).padStart(2, "0");
    const nowStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`;

    // Append user message first so pending bubble sits right below it and never enters historyPayload
    appendChatBubble("user", clean, nowStr);

    const historyPayload = renderedMessages.map((m) => ({
      role: m.role,
      content: m.content,
      timestamp: m.timestamp,
      emotion: m.emotion,
    }));

    const seq = startPendingTurn();

    try {
      const res = await invoke("send_user_message", {
        text: clean,
        history: historyPayload,
      });

      if (seq !== pendingRequestSeq || res?.cancelled) return;
      clearPendingBubble();
      handleLlmReply(res);
    } catch (err) {
      if (seq !== pendingRequestSeq) return;
      console.error("Message send error:", err);
      clearPendingBubble();
      handleLlmReply({
        emotion: "woozy_face",
        reply: `머리가 잠깐 멍해졌어요.. (${err})`,
        is_alarm_trigger: false,
      });
    } finally {
      finishPendingTurn(seq, false);
    }
  }

  function handleLlmReply(res) {
    const emo = res.emotion || currentEmotion;
    setEmotion(emo);

    if (res.new_nickname && res.new_nickname.trim()) {
      profile.nickname = res.new_nickname.trim();
      nickLabel.textContent = profile.nickname;
    }

    const now = new Date();
    const pad = (n) => String(n).padStart(2, "0");
    const nowStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`;

    appendChatBubble("assistant", res.reply, nowStr, emo);
    showBubble(res.reply, res.is_alarm_trigger ? 25000 : 12000);
    if (res.searched_music && res.searched_music.trim()) {
      setTemporaryStatus(`🎵 iTunes 검색 반영: ${res.searched_music}`, 4000);
    } else {
      statusLabel.textContent = getDefaultStatusText();
    }

    if (res.is_alarm_trigger) {
      playAlarmBeep();
      shakeWindow();
    }
  }

  // Event Listeners Setup
  function setupEvents() {
    // Tab to toggle mode, Esc to cancel/hide
    window.addEventListener("keydown", (e) => {
      if (e.key === "Tab") {
        e.preventDefault();
        toggleChatMode();
      } else if (e.key === "Escape") {
        if (!settingsModal.classList.contains("hidden")) {
          closeSettingsModal();
        } else if (!emojiModal.classList.contains("hidden")) {
          closeEmojiPickerModal();
        } else if (chatMode) {
          toggleChatMode(false);
        } else {
          invoke("quit_app").catch(() => {});
        }
      }
    });

    // Window dragging handlers (macOS native dragging)
    const chatHeader = document.querySelector(".chat-header");
    if (chatHeader) {
      chatHeader.addEventListener("mousedown", (e) => {
        if (e.button === 0 && !e.target.closest("button, input, select, textarea")) {
          invoke("start_dragging").catch(() => {});
        }
      });
    }

    const chatFooter = document.querySelector(".chat-footer");
    if (chatFooter) {
      chatFooter.addEventListener("mousedown", (e) => {
        if (e.button === 0 && !e.target.closest("button, input, select, textarea, .resize-grip")) {
          invoke("start_dragging").catch(() => {});
        }
      });
    }

    bubbleBox.addEventListener("mousedown", (e) => {
      if (e.button === 0) {
        invoke("start_dragging").catch(() => {});
      }
    });

    // Float input & avatar clicks / dragging
    let faceDragStart = null;

    faceWrapper.addEventListener("mousedown", (e) => {
      if (e.button === 2) {
        // Right click quits app (PySide6 behavior)
        invoke("quit_app").catch(() => {});
        return;
      }
      if (e.button === 0) {
        faceDragStart = { x: e.screenX, y: e.screenY, time: Date.now() };
        invoke("start_dragging").catch(() => {});
      }
    });

    faceWrapper.addEventListener("click", (e) => {
      if (faceDragStart) {
        const moved = Math.hypot(e.screenX - faceDragStart.x, e.screenY - faceDragStart.y);
        if (moved > 5) {
          return; // Was dragged, not a single click
        }
      }
      if (e.detail === 1) {
        // Single click: toggle input bar in mini mode
        floatInputBox.classList.toggle("hidden");
        if (!floatInputBox.classList.contains("hidden")) {
          floatInput.focus();
        }
      }
    });

    faceWrapper.addEventListener("dblclick", (e) => {
      e.preventDefault();
      toggleChatMode(true);
    });

    floatInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        sendMessage(floatInput.value);
      }
    });

    // Chat mode input auto-resizing
    chatInput.addEventListener("input", () => {
      chatInput.style.height = "auto";
      const newHeight = Math.min(72, Math.max(36, chatInput.scrollHeight));
      chatInput.style.height = `${newHeight}px`;
    });

    chatInput.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        sendMessage(chatInput.value);
      }
    });

    // Top control buttons
    providerBtn.addEventListener("click", async () => {
      const wasThinking = isThinking || Boolean(pendingBubbleEl);
      if (wasThinking) {
        cancelActiveTurn(null, false, false);
      }
      try {
        const nextCfg = await invoke("toggle_provider");
        config = nextCfg;
        refreshProviderButton();
        const label = getProviderDisplayLabel(config.active_provider);
        if (wasThinking) {
          appendSystemNotice(`엔진을 전환하여 이전 요청을 중단했습니다 (${label})`);
          setTemporaryStatus(`엔진 전환: ${label} · 이전 요청 중단`, 3500);
          showBubble(`엔진 전환: ${label}`, 3000);
        } else {
          setTemporaryStatus(`엔진 전환: ${label}`, 3500);
        }
      } catch (err) {
        console.error("Failed to toggle provider:", err);
      }
    });

    backupBtn.addEventListener("click", async () => {
      try {
        const res = await invoke("create_backup");
        const filename = typeof res === "string" ? res : res.filename;
        if (res && res.backup_info) {
          renderBackupInfo(res.backup_info);
        } else {
          hasBackup = true;
        }
        setTemporaryStatus(`백업 완료 (${filename})`, 3500);
        appendSystemNotice(`대화 기록이 백업되었습니다 (${filename})`);
      } catch (err) {
        setTemporaryStatus(`백업 실패: ${err}`, 3500);
      }
    });

    collapseBtn.addEventListener("click", () => {
      toggleChatMode(false);
    });

    // Window controls
    minimizeBtn.addEventListener("click", () => {
      invoke("minimize_window").catch((err) => console.error("Minimize error:", err));
    });

    closeBtn.addEventListener("click", () => {
      invoke("quit_app").catch((err) => console.error("Quit error:", err));
    });

    // Settings modal events
    settingsBtn.addEventListener("click", openSettingsModal);
    settingsModalClose.addEventListener("click", closeSettingsModal);
    settingsModalBackdrop.addEventListener("click", closeSettingsModal);
    settingsCancelBtn.addEventListener("click", closeSettingsModal);
    settingsSaveBtn.addEventListener("click", saveSettingsFromModal);

    if (radioGemini) radioGemini.addEventListener("change", updateProviderSectionVisibility);
    if (radioOpenai) radioOpenai.addEventListener("change", updateProviderSectionVisibility);
    if (radioClaude) radioClaude.addEventListener("change", updateProviderSectionVisibility);
    if (radioLocal) radioLocal.addEventListener("change", updateProviderSectionVisibility);

    if (btnAddCustomTheme && customThemeForm) {
      btnAddCustomTheme.addEventListener("click", () => {
        if (!customThemeForm.classList.contains("hidden") && editingCustomThemeId === null) {
          closeCustomThemeForm(true);
        } else {
          openCustomThemeForm(null);
        }
      });
    }

    const previewCustomThemeInputs = () => {
      syncCustomThemeHexLabels();
      if (
        !customThemeBg ||
        !customThemeText ||
        !customThemeUserBg ||
        !customThemeUserText ||
        !customThemeAsstBg ||
        !customThemeAsstText
      ) {
        return;
      }
      const existing = editingCustomThemeId
        ? currentCustomThemes.find((t) => t.id === editingCustomThemeId)
        : null;
      applyCustomThemePreview({
        ...(existing || {}),
        bg_color: customThemeBg.value.toUpperCase(),
        text_color: customThemeText.value.toUpperCase(),
        accent_color: customThemeUserBg.value.toUpperCase(),
        user_bubble_color: customThemeUserBg.value.toUpperCase(),
        user_bubble_text_color: customThemeUserText.value.toUpperCase(),
        assistant_bubble_color: customThemeAsstBg.value.toUpperCase(),
        assistant_bubble_text_color: customThemeAsstText.value.toUpperCase(),
      });
    };

    [
      customThemeBg,
      customThemeText,
      customThemeUserBg,
      customThemeUserText,
      customThemeAsstBg,
      customThemeAsstText,
    ].forEach((el) => {
      if (el) el.addEventListener("input", previewCustomThemeInputs);
    });

    if (btnCancelCustomTheme) {
      btnCancelCustomTheme.addEventListener("click", () => {
        closeCustomThemeForm(true);
      });
    }

    if (btnSaveCustomTheme) {
      btnSaveCustomTheme.addEventListener("click", async () => {
        try {
          await commitCustomThemeFromForm();
        } catch (err) {
          setThemeActionStatus(`사용자 테마 저장 실패: ${err}`, true);
        }
      });
    }

    if (btnDownloadThemeTemplate) {
      btnDownloadThemeTemplate.addEventListener("click", async () => {
        try {
          const savedPath = await invoke("export_theme_template", {
            baseTheme: currentTheme,
          });
          setThemeActionStatus(`✓ 템플릿 저장됨: ${savedPath}`);
          setTemporaryStatus("⬇ 테마 템플릿 다운로드 완료", 3000);
        } catch (err) {
          setThemeActionStatus(`템플릿 저장 실패: ${err}`, true);
        }
      });
    }

    if (btnImportTheme && themeFileInput) {
      btnImportTheme.addEventListener("click", () => {
        themeFileInput.value = "";
        themeFileInput.click();
      });

      themeFileInput.addEventListener("change", async (e) => {
        const file = e.target.files && e.target.files[0];
        if (!file) return;
        try {
          const jsonContent = await file.text();
          const res = await invoke("import_theme_file", { jsonContent });
          currentCustomThemes = res.custom_themes || [];
          if (config) {
            config.custom_themes = currentCustomThemes;
            config.theme = res.theme;
          }
          renderThemePickerGrid();
          applyThemeVisual(res.theme);
          const appliedName = res.applied_name || getThemeDisplayName(res.theme);
          setThemeActionStatus(`✓ '${appliedName}' 테마 파일이 적용되었습니다.`);
          setTemporaryStatus(`🎨 테마 적용: ${appliedName}`, 3500);
        } catch (err) {
          setThemeActionStatus(`테마 적용 실패: ${err}`, true);
        } finally {
          themeFileInput.value = "";
        }
      });
    }

    function bindSamplingControl(rangeEl, numEl, minVal, maxVal, clampFn) {
      if (rangeEl) {
        rangeEl.addEventListener("input", (e) => {
          const val = clampFn(e.target.value);
          if (numEl) numEl.value = val.toFixed(2);
          scheduleSamplingApply(150);
        });
        rangeEl.addEventListener("change", (e) => {
          if (samplingDebounceTimer) {
            clearTimeout(samplingDebounceTimer);
            samplingDebounceTimer = null;
          }
          const val = clampFn(e.target.value);
          if (numEl) numEl.value = val.toFixed(2);
          applySamplingImmediately();
        });
      }

      if (numEl) {
        numEl.addEventListener("input", (e) => {
          const parsed = Number.parseFloat(e.target.value);
          if (Number.isFinite(parsed) && parsed >= minVal && parsed <= maxVal) {
            const val = clampFn(parsed);
            if (rangeEl) rangeEl.value = val.toFixed(2);
            scheduleSamplingApply(220);
          }
        });
        const commitNum = (e) => {
          if (samplingDebounceTimer) {
            clearTimeout(samplingDebounceTimer);
            samplingDebounceTimer = null;
          }
          const val = clampFn(e.target.value);
          numEl.value = val.toFixed(2);
          if (rangeEl) rangeEl.value = val.toFixed(2);
          applySamplingImmediately();
        };
        numEl.addEventListener("change", commitNum);
        numEl.addEventListener("blur", commitNum);
      }
    }

    bindSamplingControl(cfgTemperatureRange, cfgTemperatureNum, 0.0, 2.0, clampTemperature);
    bindSamplingControl(cfgTopPRange, cfgTopPNum, 0.05, 1.0, clampTopP);
    bindSamplingControl(cfgMinPRange, cfgMinPNum, 0.0, 0.5, clampMinP);

    if (btnSyncAppleMusic) {
      btnSyncAppleMusic.addEventListener("click", async () => {
        btnSyncAppleMusic.disabled = true;
        const prevText = btnSyncAppleMusic.textContent;
        btnSyncAppleMusic.textContent = "불러오는 중...";
        if (musicSyncStatus) {
          musicSyncStatus.classList.remove("error", "ok");
          musicSyncStatus.textContent = "Apple Music 앱에서 즐겨찾기·플레이리스트를 읽어오는 중...";
        }
        try {
          const status = await invoke("sync_apple_music");
          renderMusicLibraryStatus(status, "동기화 완료");
          setTemporaryStatus(
            `🎵 Apple Music 동기화 완료 (즐겨찾기 ${status.favorite_count}곡 · 플리 ${status.playlist_count}개)`,
            4500
          );
        } catch (err) {
          renderMusicLibraryStatus(null, String(err), true);
        } finally {
          btnSyncAppleMusic.disabled = false;
          btnSyncAppleMusic.textContent = prevText;
        }
      });
    }

    if (btnClearAppleMusic) {
      btnClearAppleMusic.addEventListener("click", async () => {
        try {
          const status = await invoke("clear_apple_music");
          renderMusicLibraryStatus(status, "동기화된 Apple Music 데이터를 삭제했습니다.");
          setTemporaryStatus("Apple Music 스냅샷 초기화 완료", 3000);
        } catch (err) {
          renderMusicLibraryStatus(null, String(err), true);
        }
      });
    }

    if (btnOpenBackupDir) {
      btnOpenBackupDir.addEventListener("click", async () => {
        try {
          const openedPath = await invoke("open_backup_dir");
          const latestInfo = await invoke("get_backup_info").catch(() => null);
          const openerLabel = appPlatform === "windows" ? "탐색기" : (appPlatform === "macos" ? "Finder" : "파일 관리자");
          renderBackupInfo(latestInfo, `${openerLabel}에서 폴더를 열었습니다`);
          setTemporaryStatus(`📂 백업 폴더 열기: ${openedPath}`, 3000);
        } catch (err) {
          renderBackupInfo(null, String(err), true);
        }
      });
    }

    if (btnPickBackupDir) {
      btnPickBackupDir.addEventListener("click", async () => {
        btnPickBackupDir.disabled = true;
        try {
          const updatedInfo = await invoke("pick_backup_dir");
          if (updatedInfo) {
            renderBackupInfo(updatedInfo, "백업 폴더 변경 완료");
            statusLabel.textContent = getDefaultStatusText();
            setTemporaryStatus("📁 백업 폴더가 변경되었습니다", 3000);
          }
        } catch (err) {
          renderBackupInfo(null, String(err), true);
        } finally {
          btnPickBackupDir.disabled = false;
        }
      });
    }

    if (btnApplyBackupDir && cfgBackupDir) {
      btnApplyBackupDir.addEventListener("click", async () => {
        try {
          const updatedInfo = await invoke("set_backup_dir", {
            dir: cfgBackupDir.value.trim(),
          });
          renderBackupInfo(updatedInfo, "백업 폴더 적용 완료");
          statusLabel.textContent = getDefaultStatusText();
          setTemporaryStatus("💾 백업 폴더가 적용되었습니다", 3000);
        } catch (err) {
          renderBackupInfo(null, String(err), true);
        }
      });
    }

    if (btnResetBackupDir) {
      btnResetBackupDir.addEventListener("click", async () => {
        try {
          const updatedInfo = await invoke("set_backup_dir", { dir: "" });
          renderBackupInfo(updatedInfo, "기본 경로로 복원됨");
          statusLabel.textContent = getDefaultStatusText();
          setTemporaryStatus("💾 기본 백업 경로로 복원되었습니다", 3000);
        } catch (err) {
          renderBackupInfo(null, String(err), true);
        }
      });
    }

    if (radioStorageJson) {
      radioStorageJson.addEventListener("change", async () => {
        updateStorageFieldsVisibility();
        if (radioStorageJson.checked) {
          try {
            const updated = await invoke("set_storage_config", {
              mode: "json",
              databaseUrl: cfgDtokDbUrl ? cfgDtokDbUrl.value.trim() : "",
            });
            if (config) config.storage = updated;
            setStorageDbStatus("✓ 로컬 JSON 저장 모드로 전환되었습니다.");
          } catch (err) {
            setStorageDbStatus(String(err), true);
          }
        }
      });
    }

    if (radioStoragePostgres) {
      radioStoragePostgres.addEventListener("change", () => {
        updateStorageFieldsVisibility();
        setStorageDbStatus("PostgreSQL Connection String을 입력한 뒤 [연결 테스트] 또는 [적용]을 눌러주세요.");
      });
    }

    if (btnApplyStorageDb) {
      btnApplyStorageDb.addEventListener("click", async () => {
        const mode = radioStoragePostgres && radioStoragePostgres.checked ? "postgres" : "json";
        const databaseUrl = cfgDtokDbUrl ? cfgDtokDbUrl.value.trim() : "";
        try {
          const updated = await invoke("set_storage_config", { mode, databaseUrl });
          if (config) config.storage = updated;
          setStorageDbStatus(
            mode === "postgres"
              ? "✓ PostgreSQL 저장소 설정이 .env에 저장 및 적용되었습니다."
              : "✓ 로컬 JSON 저장소로 적용되었습니다."
          );
          setTemporaryStatus(`🗄️ 저장소 모드: ${mode.toUpperCase()}`, 3000);
        } catch (err) {
          setStorageDbStatus(String(err), true);
        }
      });
    }

    if (btnTestAppDb) {
      btnTestAppDb.addEventListener("click", async () => {
        const databaseUrl = cfgDtokDbUrl ? cfgDtokDbUrl.value.trim() : "";
        btnTestAppDb.disabled = true;
        setStorageDbStatus("PostgreSQL 연결 및 테이블 확인 중...");
        try {
          const msg = await invoke("test_app_db", { databaseUrl });
          setStorageDbStatus(`✓ ${msg}`);
        } catch (err) {
          setStorageDbStatus(String(err), true);
        } finally {
          btnTestAppDb.disabled = false;
        }
      });
    }

    if (btnMigrateJsonDb) {
      btnMigrateJsonDb.addEventListener("click", async () => {
        const databaseUrl = cfgDtokDbUrl ? cfgDtokDbUrl.value.trim() : "";
        btnMigrateJsonDb.disabled = true;
        setStorageDbStatus("기존 로컬 JSON 데이터를 PostgreSQL로 가져오는 중...");
        try {
          const summary = await invoke("migrate_json_to_db", { databaseUrl });
          setStorageDbStatus(`✓ ${summary.message}`);
          setTemporaryStatus(`🗄️ ${summary.message}`, 4500);
        } catch (err) {
          setStorageDbStatus(String(err), true);
        } finally {
          btnMigrateJsonDb.disabled = false;
        }
      });
    }

    if (cfgWebhookEnabled) {
      cfgWebhookEnabled.addEventListener("change", () => {
        updateWebhookFieldsVisibility();
        const isOn = cfgWebhookEnabled.checked;
        saveWebhookConfigImmediately(
          isOn
            ? "외부 연동이 활성화되었습니다. 전송 방식과 연결 정보를 입력해 주세요."
            : "외부 연동이 비활성화되었습니다."
        );
      });
    }

    if (radioWebhookHttp) {
      radioWebhookHttp.addEventListener("change", () => {
        updateWebhookFieldsVisibility();
        saveWebhookConfigImmediately("✓ 전송 방식이 HTTP API로 설정되었습니다.");
      });
    }

    if (radioWebhookPostgres) {
      radioWebhookPostgres.addEventListener("change", () => {
        updateWebhookFieldsVisibility();
        saveWebhookConfigImmediately("✓ 전송 방식이 PostgreSQL Direct로 설정되었습니다.");
      });
    }

    if (cfgWebhookUseAppDb) {
      cfgWebhookUseAppDb.addEventListener("change", () => {
        updateWebhookFieldsVisibility();
        saveWebhookConfigImmediately(
          cfgWebhookUseAppDb.checked
            ? "✓ d-tok PostgreSQL DB 연결을 재사용하도록 설정되었습니다."
            : "외부 연동 전용 PostgreSQL Connection String을 입력해 주세요."
        );
      });
    }

    if (btnApplyWebhook) {
      btnApplyWebhook.addEventListener("click", () => {
        const url = cfgWebhookUrl ? cfgWebhookUrl.value.trim() : "";
        if (!url || !(url.startsWith("http://") || url.startsWith("https://"))) {
          setWebhookConfigStatus("http:// 또는 https://로 시작하는 Endpoint URL을 입력해 주세요.", true);
          return;
        }
        saveWebhookConfigImmediately("✓ 외부 연동 Endpoint가 저장되었습니다.");
      });
    }

    if (btnApplyWebhookDb) {
      btnApplyWebhookDb.addEventListener("click", () => {
        const reuse = Boolean(cfgWebhookUseAppDb && cfgWebhookUseAppDb.checked);
        const dbUrl = cfgWebhookDbUrl ? cfgWebhookDbUrl.value.trim() : "";
        if (!reuse && !(dbUrl.startsWith("postgres://") || dbUrl.startsWith("postgresql://"))) {
          setWebhookConfigStatus("postgres:// 또는 postgresql:// 로 시작하는 Connection String을 입력해 주세요.", true);
          return;
        }
        saveWebhookConfigImmediately("✓ 외부 연동 PostgreSQL 설정이 .env에 저장되었습니다.");
      });
    }

    if (btnTestWebhookDb) {
      btnTestWebhookDb.addEventListener("click", async () => {
        const useAppDb = Boolean(cfgWebhookUseAppDb && cfgWebhookUseAppDb.checked);
        const databaseUrl = cfgWebhookDbUrl ? cfgWebhookDbUrl.value.trim() : "";
        btnTestWebhookDb.disabled = true;
        setWebhookConfigStatus("PostgreSQL Direct 연결 및 threads_inbox 테이블 확인 중...");
        try {
          const msg = await invoke("test_webhook_db", { useAppDb, databaseUrl });
          setWebhookConfigStatus(`✓ ${msg}`);
        } catch (err) {
          setWebhookConfigStatus(String(err), true);
        } finally {
          btnTestWebhookDb.disabled = false;
        }
      });
    }

    if (cfgWebhookVisibility) {
      cfgWebhookVisibility.addEventListener("change", () => {
        saveWebhookConfigImmediately("✓ 기본 공개 범위가 적용되었습니다.");
      });
    }

    if (cfgWebhookTonePrompt) {
      cfgWebhookTonePrompt.addEventListener("blur", () => {
        saveWebhookConfigImmediately("✓ 추출 · 톤 프롬프트가 저장되었습니다.");
      });
    }

    if (btnWebhookVisibility) {
      btnWebhookVisibility.addEventListener("click", () => {
        if (!pendingWebhookCandidate) return;
        pendingWebhookCandidate.visibility =
          pendingWebhookCandidate.visibility === "public" ? "private" : "public";
        refreshWebhookVisibilityButton();
      });
    }

    if (btnWebhookDismiss) {
      btnWebhookDismiss.addEventListener("click", () => {
        hideWebhookCaptureBanner();
      });
    }

    if (btnWebhookSend) {
      btnWebhookSend.addEventListener("click", () => {
        const candidate = pendingWebhookCandidate;
        if (!candidate) return;
        hideWebhookCaptureBanner();
        const isPgDirect = config?.webhook?.transport === "postgres";
        setTemporaryStatus(
          isPgDirect
            ? "🗄️ PostgreSQL DB로 글감 직접 저장 중..."
            : "🔗 외부 연동 서버로 대화 원문 전송 중...",
          15000
        );

        invoke("send_webhook_inbox", { payload: candidate })
          .then((res) => {
            const prefix = res && res.inserted > 0 ? "✓ " : "🔗 ";
            setTemporaryStatus(`${prefix}${res?.message || "전송 완료"}`, 4500);
          })
          .catch((err) => {
            const rawErr = String(err || "알 수 없는 오류");
            const errMsg = rawErr.startsWith("전송 실패") ? rawErr : `전송 실패: ${rawErr}`;
            setTemporaryStatus(`❌ ${errMsg}`, 6500);
            appendSystemNotice(`❌ ${errMsg}`);
          });
      });
    }

    localPresetSelect.addEventListener("change", (e) => {
      const val = e.target.value;
      if (val.startsWith("custom:")) {
        const id = val.replace("custom:", "");
        const cp = currentCustomPresets.find((p) => p.id === id);
        if (cp) {
          cfgLocalUrl.value = cp.api_url;
          cfgLocalModel.value = cp.model;
          cfgLocalKey.value = cp.api_key;
        }
        btnDelCustomPreset.classList.remove("hidden");
      } else {
        const bp = BUILTIN_LOCAL_PRESETS[val];
        if (bp) {
          cfgLocalUrl.value = bp.url;
          cfgLocalModel.value = bp.model;
          cfgLocalKey.value = bp.key;
        }
        btnDelCustomPreset.classList.add("hidden");
      }
      customPresetForm.classList.add("hidden");
    });

    btnAddCustomPreset.addEventListener("click", () => {
      customPresetForm.classList.toggle("hidden");
      if (!customPresetForm.classList.contains("hidden")) {
        customName.value = "";
        customUrl.value = "http://localhost:8000/v1/chat/completions";
        customModel.value = "custom-model";
        customKey.value = "not-needed";
        customName.focus();
      }
    });

    btnCancelCustomPreset.addEventListener("click", () => {
      customPresetForm.classList.add("hidden");
    });

    btnSaveCustomPreset.addEventListener("click", () => {
      const name = customName.value.trim();
      const url = customUrl.value.trim();
      const model = customModel.value.trim() || "custom-model";
      const key = customKey.value.trim() || "not-needed";

      if (!name || !url) {
        alert("프로그램 이름과 API Endpoint URL을 입력해주세요.");
        return;
      }

      const newId = Date.now().toString();
      const newPreset = {
        id: newId,
        name,
        api_url: url,
        model,
        api_key: key,
      };

      currentCustomPresets.push(newPreset);
      renderLocalPresetOptions(`custom:${newId}`);

      cfgLocalUrl.value = url;
      cfgLocalModel.value = model;
      cfgLocalKey.value = key;
      customPresetForm.classList.add("hidden");
    });

    btnDelCustomPreset.addEventListener("click", () => {
      const val = localPresetSelect.value;
      if (val.startsWith("custom:")) {
        const id = val.replace("custom:", "");
        currentCustomPresets = currentCustomPresets.filter((p) => p.id !== id);
        renderLocalPresetOptions("mlx");
        const def = BUILTIN_LOCAL_PRESETS["mlx"];
        cfgLocalUrl.value = def.url;
        cfgLocalModel.value = def.model;
        cfgLocalKey.value = def.key;
      }
    });

    function bindKeyEyeToggle(btn, input) {
      if (!btn || !input) return;
      btn.addEventListener("click", () => {
        if (input.type === "password") {
          input.type = "text";
          btn.textContent = "🔒";
        } else {
          input.type = "password";
          btn.textContent = "👁";
        }
      });
    }

    bindKeyEyeToggle(toggleGeminiKeyVisibility, cfgGeminiKey);
    bindKeyEyeToggle(toggleOpenaiKeyVisibility, cfgOpenaiKey);
    bindKeyEyeToggle(toggleClaudeKeyVisibility, cfgClaudeKey);
    bindKeyEyeToggle(toggleDtokDbUrlVisibility, cfgDtokDbUrl);
    bindKeyEyeToggle(toggleWebhookDbUrlVisibility, cfgWebhookDbUrl);

    // Emoji modal events
    emojiModalClose.addEventListener("click", closeEmojiPickerModal);
    emojiModalBackdrop.addEventListener("click", closeEmojiPickerModal);
    emojiSearchInput.addEventListener("input", (e) => {
      renderEmojiGrid(e.target.value);
    });

    // Tauri background events (alarm, wake, idle)
    listen("dtok://alarm", async (event) => {
      const taskStr = event.payload || "할 일";
      playAlarmBeep();
      shakeWindow();
      const historyPayload = renderedMessages.map((m) => ({
        role: m.role,
        content: m.content,
        timestamp: m.timestamp,
        emotion: m.emotion,
      }));
      const seq = startPendingTurn("알람 안내 대기 중");
      showBubble(`알람: ${taskStr}`, 25000);

      try {
        const res = await invoke("trigger_alarm_turn", {
          history: historyPayload,
          alarmTask: taskStr,
        });
        if (seq !== pendingRequestSeq || res?.cancelled) return;
        clearPendingBubble();
        handleLlmReply(res);
      } catch (err) {
        console.error("Alarm trigger error:", err);
      } finally {
        finishPendingTurn(seq, true);
      }
    });

    listen("dtok://wake", async () => {
      if (isThinking) return;
      triggerGreeting();
    });

    listen("dtok://webhook-candidate", (event) => {
      if (event && event.payload) {
        showWebhookCaptureBanner(event.payload);
      }
    });

    listen("dtok://idle", async () => {
      if (isThinking) return;
      const historyPayload = renderedMessages.map((m) => ({
        role: m.role,
        content: m.content,
        timestamp: m.timestamp,
        emotion: m.emotion,
      }));
      const seq = startPendingTurn();
      try {
        const res = await invoke("trigger_idle_turn", {
          history: historyPayload,
        });
        if (seq !== pendingRequestSeq || res?.cancelled) return;
        clearPendingBubble();
        handleLlmReply(res);
      } catch (err) {
        console.error("Idle turn error:", err);
      } finally {
        finishPendingTurn(seq, true);
      }
    });
  }

  async function triggerGreeting() {
    const historyPayload = renderedMessages.map((m) => ({
      role: m.role,
      content: m.content,
      timestamp: m.timestamp,
      emotion: m.emotion,
    }));
    const seq = startPendingTurn();

    try {
      const res = await invoke("trigger_greeting_turn", {
        history: historyPayload,
      });
      if (seq !== pendingRequestSeq || res?.cancelled) return;
      clearPendingBubble();
      handleLlmReply(res);
    } catch (err) {
      if (seq !== pendingRequestSeq) return;
      console.error("Greeting trigger error:", err);
      clearPendingBubble();
      setEmotion("grinning_face");
      if (!isTempStatusActive) {
        statusLabel.textContent = getDefaultStatusText();
      }
      showBubble("안녕하세요! 준비가 완료됐어요.", 10000);
    } finally {
      finishPendingTurn(seq, true);
    }
  }

  // Initialization
  async function init() {
    setupEvents();

    try {
      const initData = await invoke("get_initial_data");
      profile = initData.profile;
      config = initData.config;
      currentCustomThemes = config?.custom_themes || [];
      applyThemeVisual(config?.theme || "warm-paper");
      hasBackup = initData.has_backup;
      lastBackupDate = initData.last_backup_date || null;
      appPlatform = initData.platform || "macos";
      if (appPlatform !== "macos") {
        const musicGroup = document.querySelector(".music-sync-group");
        if (musicGroup) musicGroup.classList.add("hidden");
        if (btnOpenBackupDir) btnOpenBackupDir.title = "현재 백업 폴더 열기";
      }
      allEmojis = initData.all_emojis || [];

      for (const e of allEmojis) {
        emojiMap.set(e.name, e.data_url);
      }

      nickLabel.textContent = profile.nickname || "이름 정하는 중...";
      statusLabel.textContent = getDefaultStatusText();
      refreshProviderButton();

      setEmotion(initData.default_emotion || "grinning_face");

      if (initData.had_forgotten && !hasBackup) {
        appendSystemNotice("이전 대화는 잊혀졌습니다.");
      }

      if (initData.total_chat_count > initData.chat_history.length) {
        appendSystemNotice(`이전 대화 ${initData.total_chat_count - initData.chat_history.length}건은 백업 파일에 보관되어 있습니다.`);
      }

      for (const entry of initData.chat_history) {
        appendChatBubble(entry.role, entry.content, entry.timestamp, entry.emotion);
      }

      // Check last emotion from assistant history
      const lastAssistant = [...initData.chat_history].reverse().find((m) => m.role === "assistant" && m.emotion);
      if (lastAssistant && lastAssistant.emotion) {
        setEmotion(lastAssistant.emotion);
      }

      showBubble("...", 10000);

      // Trigger initial greeting matching PySide6 behavior
      triggerGreeting();
    } catch (err) {
      console.error("Initialization error:", err);
      statusLabel.textContent = "온라인";
    }
  }

  // Run on DOM ready
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
