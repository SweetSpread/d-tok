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
  const btnSyncAppleMusic = document.getElementById("btn-sync-apple-music");
  const btnClearAppleMusic = document.getElementById("btn-clear-apple-music");
  const musicSyncStatus = document.getElementById("music-sync-status");
  const musicSyncPlaylists = document.getElementById("music-sync-playlists");
  let samplingDebounceTimer = null;
  let samplingBadgeTimer = null;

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
    if (hasBackup) {
      return "온라인 · 백업됨 (영구 보관)";
    }
    return "온라인 · 최근 20일 대화 보관";
  }

  function setTemporaryStatus(text, durationMs = 3000) {
    if (statusResetTimer) {
      clearTimeout(statusResetTimer);
    }
    statusLabel.textContent = text;
    statusResetTimer = setTimeout(() => {
      statusLabel.textContent = isThinking ? "입력 중..." : getDefaultStatusText();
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
  }

  async function saveSettingsFromModal() {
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

    try {
      const updatedCfg = await invoke("save_settings", { settings: payload });
      config = updatedCfg;
      refreshProviderButton();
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

  // Sending Messages
  async function sendMessage(text) {
    const clean = text.trim();
    if (!clean || isThinking) return;

    chatInput.value = "";
    chatInput.style.height = "36px";
    floatInput.value = "";

    isThinking = true;
    statusLabel.textContent = "입력 중...";
    setEmotion("thinking_face", false);
    showBubble("...", 0);

    const now = new Date();
    const pad = (n) => String(n).padStart(2, "0");
    const nowStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}`;

    // Append to UI
    appendChatBubble("user", clean, nowStr);

    try {
      const historyPayload = renderedMessages.map((m) => ({
        role: m.role,
        content: m.content,
        timestamp: m.timestamp,
        emotion: m.emotion,
      }));

      const res = await invoke("send_user_message", {
        text: clean,
        history: historyPayload,
      });

      handleLlmReply(res);
    } catch (err) {
      console.error("Message send error:", err);
      handleLlmReply({
        emotion: "woozy_face",
        reply: `머리가 잠깐 멍해졌어요.. (${err})`,
        is_alarm_trigger: false,
      });
    } finally {
      isThinking = false;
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
      try {
        const nextCfg = await invoke("toggle_provider");
        config = nextCfg;
        refreshProviderButton();
        const label = config.active_provider === "local" ? `로컬 LLM (${config.local?.model || "local"})` : "Cloud Gemini";
        setTemporaryStatus(`엔진 전환: ${label}`, 3500);
      } catch (err) {
        console.error("Failed to toggle provider:", err);
      }
    });

    backupBtn.addEventListener("click", async () => {
      try {
        const filename = await invoke("create_backup");
        hasBackup = true;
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
      isThinking = true;
      statusLabel.textContent = "알람 안내 중...";
      setEmotion("thinking_face", false);
      showBubble(`알람: ${taskStr}`, 25000);

      try {
        const historyPayload = renderedMessages.map((m) => ({
          role: m.role,
          content: m.content,
          timestamp: m.timestamp,
          emotion: m.emotion,
        }));
        const res = await invoke("trigger_alarm_turn", {
          history: historyPayload,
          alarmTask: taskStr,
        });
        handleLlmReply(res);
      } catch (err) {
        console.error("Alarm trigger error:", err);
      } finally {
        isThinking = false;
      }
    });

    listen("dtok://wake", async () => {
      triggerGreeting();
    });

    listen("dtok://idle", async () => {
      if (isThinking) return;
      isThinking = true;
      try {
        const historyPayload = renderedMessages.map((m) => ({
          role: m.role,
          content: m.content,
          timestamp: m.timestamp,
          emotion: m.emotion,
        }));
        const res = await invoke("trigger_idle_turn", {
          history: historyPayload,
        });
        handleLlmReply(res);
      } catch (err) {
        console.error("Idle turn error:", err);
      } finally {
        isThinking = false;
      }
    });
  }

  async function triggerGreeting() {
    isThinking = true;
    statusLabel.textContent = "입력 중...";
    setEmotion("thinking_face", false);
    showBubble("...", 0);

    try {
      const historyPayload = renderedMessages.map((m) => ({
        role: m.role,
        content: m.content,
        timestamp: m.timestamp,
        emotion: m.emotion,
      }));
      const res = await invoke("trigger_greeting_turn", {
        history: historyPayload,
      });
      handleLlmReply(res);
    } catch (err) {
      console.error("Greeting trigger error:", err);
      setEmotion("grinning_face");
      statusLabel.textContent = getDefaultStatusText();
      showBubble("안녕하세요! 준비가 완료됐어요.", 10000);
    } finally {
      isThinking = false;
    }
  }

  // Initialization
  async function init() {
    setupEvents();

    try {
      const initData = await invoke("get_initial_data");
      profile = initData.profile;
      config = initData.config;
      hasBackup = initData.has_backup;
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
