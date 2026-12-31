// Harness de lógica pura do cliente: extrai o bloco marcado do web/app.js
// e testa as funções sem navegador (qualidade, atalhos, sons, busca…).
// Rodar: node testes-logica.mjs
import fs from "node:fs";
import { createHash } from "node:crypto";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dir = path.dirname(fileURLToPath(import.meta.url));
const app = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
const start = app.indexOf("/* === lógica pura (testável) — início ===");
const end = app.indexOf("/* === lógica pura (testável) — fim === */");
if (start < 0 || end < 0) { console.error("bloco de lógica pura não encontrado"); process.exit(1); }
const block = app.slice(start, end);
const api = new Function(
  block + "\nreturn { escapeHtml, classifyQuality, qualityTitle, summarizeStats," +
  " shortcutConflict, SOUND_PATTERNS, soundGate, foldText, searchMessages," +
  " highlightSnippet, countWatchers, validateUploadFile, formatBytes," +
  " statusLabel, EMOJI_CATEGORIES, SOUNDBOARD_SOUNDS, mungeOpusStereo," +
  " normalizeCustomSounds, customSoundCheck, soundboardLabel," +
  " parseGlobalShortcut, createGlobalShortcutHandler," +
  " screenBitrateForWatchers, CAMERA_MAX_BITRATE_BPS, iceRestartDelayMs," +
  " ICE_RESTART_MAX_ATTEMPTS, normalizeBans, normalizeOwnerLog," +
  " isZombieConnection, trayShouldNotify, validPersonalCode," +
  " isServerSilenced, peerVolumePlan, clampUserVolume," +
  " formatUptime, adminLogMatches, passwordSourceLabel," +
  " validRoleColor, roleForNameFrom, welcomePreview, afkMinutesLabel, isAfkRoom," +
  " formatContent, autocompleteContext, HOUSE_COMMANDS, EMOJI_NAMES," +
  " PERMISSION_DEFS, hasPerm, isModeratorClient, anyRoleHasPerm," +
  " timeoutRemainingLabel, quotaPercent, formatGameDuration," +
  " presenceSubLabel, parseExtraGames, urlBase64ToUint8Array," +
  " mergeHistory, nextScreenFactor, screenBitrateForPeer," +
  " screenCardShape, screenButtonLabel, screenBarHint," +
  " ytShouldLoadPlayer, ytStateEventIsEcho," +
  " mentionsName, ytEndedShouldReport," +
  " reactionPendingKey, optimisticReactions, editKeyAction," +
  " normalizeReadState, advanceReadMarker, mentionIsUnread," +
  " countUnreadMentions, unreadBadgeLabel, linkPreviewCardHtml," +
  " arrayBufferToBase64Url, summarizeOutboundVideoLoss, wantsMyScreen," +
  " wantsMyCamera, outgoingVideoPlan, watchListsFor, canHearSoundboard," +
  " screenEchoWarning, activeTimeoutsCount, adminEditKey," +
  " adminRestoreDecision, sessionRevokedPlan, mobileVoiceSupport," +
  " mediaSessionPlan, composerKeyAction, COMPOSER_MAX_HEIGHT," +
  " composerHeight, isNearBottom, shouldAutoScroll, newMessagesLabel," +
  " anchoredScrollTop, reactionWhoLabel, spoilerKey, isDmMessage," +
  " dmOtherNick, messageAuthorId, messageAuthorName, normalizeDrafts," +
  " DRAFTS_MAX_ENTRIES, DRAFT_MAX_CHARS, restoreDecision," +
  " replyTargetsMe, messageCallKind, normalizeNotifyPrefs," +
  " notifyPrefsEqual, channelNotifyMode, isUserMuted," +
  " withChannelNotifyMode, withToggledMutedUser, notifyDecision," +
  " NOTIFY_MAX_CHANNELS, NOTIFY_MAX_USERS, normalizeKnownMembers," +
  " offlineMembers, relativeTimeLabel, lastSeenLabel," +
  " normalizeDmSummaries, dmSummaryFromMessages, mergeDmSummaries," +
  " dmPreviewLabel, normalizeClosedDms, closedDmsFor, withClosedDm," +
  " nickChangeWarning, ytStopNeedsConfirm, ytItemLabel, ytErrorShouldSkip," +
  " roleMentionToken, detectMassMentionsClient, massMentionConfirmText," +
  " massMentionIsNewClient, duckingTargetFactor, duckingStepFactor," +
  " roleListAllowsClient, channelPermAllows, voiceOccupancyLabel," +
  " voiceRoomIsFull, channelBitrateCapBps, cappedBitrateBps," +
  " inviteStatus, inviteUsesLabel, summarizePeerDiag, diagReason," +
  " readableNameColor, shouldGroupMessage, sameMessageDay, isJumboEmoji," +
  " mobileStageChatView, settingsMobileView, drawerClosesForOverlay," +
  " messageSheetActions, ytEmptyHint," +
  " voiceEvictionPlan, entryRefusalPlan, presenceVoiceReconcile," +
  " fileDropPlan, deviceOptionsPlan, settingsTabNeedsDevices," +
  " deviceLabelsPlan, asyncCaptureStillValid, peerRecoveryPlan," +
  " peerRecreateDelayMs, PEER_RECREATE_MAX, deviceGonePlan," +
  " FETCH_TIMEOUTS_MS, fetchTimeoutFor, fetchErrorText," +
  " normalizePushConfirmed, pushConfirmedMatches, pushStatusPlan," +
  " pushKeyState, clientErrorPlan," +
  " historyRetryDelayMs, HISTORY_RESPONSE_TIMEOUT_MS," +
  " loginPersistPlan, loginAppRestorePlan, confirmedLoginSavePlan," +
  " ownerKeyOf, normalizeDraftsByOwner," +
  " draftsForOwner, withOwnerDrafts, normalizeReadStateByOwner," +
  " readStateForOwner, withOwnerReadState, deleteUnreadPlan," +
  " DM_SEARCH_TIMEOUT_MS, DM_SEARCH_MAX_ATTEMPTS, dmSearchRetryPlan," +
  " restorePostedPlan, MESSAGE_MAX_CHARS," +
  " messageCharCount, composerCharState, parsePushDest," +
  " pinnedPanelItems," +
  " ytAutoplayPlan, YT_AUTOPLAY_GRACE_MS, ytPausedEventPlan," +
  " ytTogglePlan, ytOverlayShouldShow," +
  " YT_API_TIMEOUT_MS, YT_API_MAX_ATTEMPTS, ytApiRetryDelayMs," +
  " ytApiLoadPlan, YT_SUBMIT_DEDUP_MS, ytSubmitPlan," +
  " appVoiceNotifyPlan, SHORTCUT_MODIFIER_CODES," +
  " globalShortcutSupportedCode, shortcutCapturePlan," +
  " shortcutMouseCapturePlan, savedShortcutProblem," +
  " membersLayoutPlan, ytPanelCompact, floatingPosition," +
  " rulesLiveDecision, voiceJoinRefusal, dmCallRefusal," +
  " restoreDestPlan, tooltipPlacement, pickTopModal," +
  " removedChannelIds, normalizeScreenQuality, typingLabel," +
  " normalizeSettings, profileSettingsPayload, profileSettingsWelcomePlan, settingsAckClearsDirty, pinSetupPlan, mascararDiagnostico, montarDiagnostico, donoParaDiagnostico, blackScreenRecoveryPlan, voiceJoinRefusalMatches, dmCallRingingPlan," +
  " classifyRemoteVideoStreams, screenQualityEffective, offerDecision, pendingWatchRecoveryPlan, gpuCodecOrder," +
  " signalQueuePlan, enterAttemptAllowed, enterClickPlan, trimUrlTail," +
  " requestNotificationPermissionSafe, safeMediaUrl, fullscreenPlan," +
  " MESSAGE_MEMORY_MAX, MESSAGE_DOM_MAX, MESSAGE_DOM_INITIAL," +
  " trimMessageList, messageWindowPlan, uploadFocusPlan," +
  " createStatsGate, speakingRms, attachmentFlushPlan, editSavePlan," +
  " shortcutButtonLabel, shortcutCaptureLabel, toastExpiryPlan," +
  " UPLOAD_ACCEPT, AVATAR_ACCEPT, UPLOAD_TYPES, normalizeThemeId, VALID_THEME_IDS, avatarInitialColor, hslLuminance, contrastWithLuminance, pickTopLayer, escapeLayerPlan, tablistNextIndex, emojiGridNextIndex, dmSearchAcceptPlan, createGenerationGate, scrollHintPlan, FORMAT_MAX_DEPTH," +
  " SPACE_LOCAL_ACTION_SELECTOR, ytSpaceShouldToggle, emojiPanelNextIndex," +
  " reconnectNowPlan, attachmentDownloadPlan, downloadProgressText," +
  " avatarInitial, adminChannelsOrdered, settingsInstantApply," +
  " PROFILE_IMAGE_SOURCE_MAX_BYTES, profileImageSourceCheck," +
  " decodedImageSizeCheck, imageHeaderSize, cutText, voiceStateLabel," +
  " normalizeSavedPins, savedPinFor, withSavedPin, isAnimatedImageName," +
  " toastIsImportant, toastEnqueue, calendarDayDiff, dateDividerKind," +
  " keyboardInsetPx, imageFallbackPlan, confirmDialogPlan, renderSignature };"
)();

let passed = 0, failed = 0;
function check(name, cond, extra = "") {
  if (cond) { passed++; console.log("  OK  " + name); }
  else { failed++; console.log("  FAIL " + name + " " + extra); }
}
const { classifyQuality, qualityTitle, summarizeStats, shortcutConflict,
  SOUND_PATTERNS, soundGate, searchMessages, highlightSnippet, countWatchers,
  escapeHtml, validateUploadFile, formatBytes, statusLabel,
  EMOJI_CATEGORIES, SOUNDBOARD_SOUNDS, mungeOpusStereo,
  normalizeCustomSounds, customSoundCheck, soundboardLabel,
  parseGlobalShortcut, createGlobalShortcutHandler,
  screenBitrateForWatchers, CAMERA_MAX_BITRATE_BPS, iceRestartDelayMs,
  ICE_RESTART_MAX_ATTEMPTS, normalizeBans, normalizeOwnerLog,
  isZombieConnection, trayShouldNotify, validPersonalCode,
  isServerSilenced, peerVolumePlan, clampUserVolume,
  formatUptime, adminLogMatches, passwordSourceLabel,
  validRoleColor, roleForNameFrom, welcomePreview, afkMinutesLabel, isAfkRoom,
  formatContent, autocompleteContext, HOUSE_COMMANDS, EMOJI_NAMES,
  PERMISSION_DEFS, hasPerm, isModeratorClient, anyRoleHasPerm,
  timeoutRemainingLabel, quotaPercent, formatGameDuration,
  presenceSubLabel, parseExtraGames, urlBase64ToUint8Array,
  mergeHistory, nextScreenFactor, screenBitrateForPeer,
  screenCardShape, screenButtonLabel, screenBarHint,
  ytShouldLoadPlayer, ytStateEventIsEcho,
  mentionsName, ytEndedShouldReport,
  reactionPendingKey, optimisticReactions, editKeyAction,
  normalizeReadState, advanceReadMarker, mentionIsUnread,
  countUnreadMentions, unreadBadgeLabel, linkPreviewCardHtml,
  arrayBufferToBase64Url, summarizeOutboundVideoLoss, wantsMyScreen,
  wantsMyCamera,
  outgoingVideoPlan, watchListsFor, canHearSoundboard,
  screenEchoWarning, activeTimeoutsCount, adminEditKey,
  adminRestoreDecision, sessionRevokedPlan, mobileVoiceSupport,
  mediaSessionPlan, composerKeyAction, COMPOSER_MAX_HEIGHT,
  composerHeight, isNearBottom, shouldAutoScroll, newMessagesLabel,
  anchoredScrollTop, reactionWhoLabel, spoilerKey, isDmMessage,
  dmOtherNick, messageAuthorId, messageAuthorName, normalizeDrafts,
  DRAFTS_MAX_ENTRIES, DRAFT_MAX_CHARS, restoreDecision,
  replyTargetsMe, messageCallKind, normalizeNotifyPrefs,
  notifyPrefsEqual, channelNotifyMode, isUserMuted,
  withChannelNotifyMode, withToggledMutedUser, notifyDecision,
  NOTIFY_MAX_CHANNELS, NOTIFY_MAX_USERS, normalizeKnownMembers,
  offlineMembers, relativeTimeLabel, lastSeenLabel,
  normalizeDmSummaries, dmSummaryFromMessages, mergeDmSummaries,
  dmPreviewLabel, normalizeClosedDms, closedDmsFor, withClosedDm,
  nickChangeWarning, ytStopNeedsConfirm, ytItemLabel, ytErrorShouldSkip,
  roleMentionToken, detectMassMentionsClient, massMentionConfirmText,
  massMentionIsNewClient, duckingTargetFactor, duckingStepFactor,
  roleListAllowsClient, channelPermAllows, voiceOccupancyLabel,
  voiceRoomIsFull, channelBitrateCapBps, cappedBitrateBps,
  inviteStatus, inviteUsesLabel, summarizePeerDiag, diagReason,
  readableNameColor, shouldGroupMessage, sameMessageDay, isJumboEmoji,
  mobileStageChatView, settingsMobileView, drawerClosesForOverlay,
  messageSheetActions, ytEmptyHint,
  voiceEvictionPlan, entryRefusalPlan, presenceVoiceReconcile,
  fileDropPlan, deviceOptionsPlan, settingsTabNeedsDevices,
  fetchTimeoutFor, fetchErrorText, normalizePushConfirmed,
  pushConfirmedMatches, pushStatusPlan, pushKeyState, clientErrorPlan,
  historyRetryDelayMs,
  loginPersistPlan, loginAppRestorePlan, confirmedLoginSavePlan,
  normalizeDraftsByOwner, draftsForOwner,
  withOwnerDrafts, normalizeReadStateByOwner, readStateForOwner,
  withOwnerReadState, deleteUnreadPlan, dmSearchRetryPlan,
  restorePostedPlan, messageCharCount,
  composerCharState, parsePushDest, pinnedPanelItems,
  deviceLabelsPlan, asyncCaptureStillValid, peerRecoveryPlan,
  peerRecreateDelayMs, PEER_RECREATE_MAX, deviceGonePlan,
  ytAutoplayPlan, YT_AUTOPLAY_GRACE_MS, ytPausedEventPlan,
  ytTogglePlan, ytOverlayShouldShow,
  YT_API_TIMEOUT_MS, YT_API_MAX_ATTEMPTS, ytApiRetryDelayMs,
  ytApiLoadPlan, YT_SUBMIT_DEDUP_MS, ytSubmitPlan, appVoiceNotifyPlan,
  globalShortcutSupportedCode, shortcutCapturePlan,
  shortcutMouseCapturePlan, savedShortcutProblem,
  membersLayoutPlan, ytPanelCompact, floatingPosition,
  rulesLiveDecision, voiceJoinRefusal, dmCallRefusal,
  restoreDestPlan, tooltipPlacement, pickTopModal,
  removedChannelIds, normalizeScreenQuality, typingLabel,
  normalizeSettings, profileSettingsPayload, profileSettingsWelcomePlan, settingsAckClearsDirty, pinSetupPlan, mascararDiagnostico, montarDiagnostico, donoParaDiagnostico, blackScreenRecoveryPlan, voiceJoinRefusalMatches, dmCallRingingPlan,
  classifyRemoteVideoStreams, screenQualityEffective,
  offerDecision, pendingWatchRecoveryPlan, gpuCodecOrder,
  signalQueuePlan, enterAttemptAllowed, enterClickPlan, trimUrlTail,
  requestNotificationPermissionSafe, safeMediaUrl, fullscreenPlan,
  MESSAGE_MEMORY_MAX, MESSAGE_DOM_MAX, MESSAGE_DOM_INITIAL,
  trimMessageList, messageWindowPlan, uploadFocusPlan,
  createStatsGate, speakingRms, attachmentFlushPlan, editSavePlan,
  shortcutButtonLabel, shortcutCaptureLabel, toastExpiryPlan,
  UPLOAD_ACCEPT, AVATAR_ACCEPT, UPLOAD_TYPES, normalizeThemeId, VALID_THEME_IDS, avatarInitialColor, hslLuminance, contrastWithLuminance, pickTopLayer, escapeLayerPlan, tablistNextIndex, emojiGridNextIndex, dmSearchAcceptPlan, createGenerationGate, scrollHintPlan, FORMAT_MAX_DEPTH,
  SPACE_LOCAL_ACTION_SELECTOR, ytSpaceShouldToggle, emojiPanelNextIndex,
  reconnectNowPlan, attachmentDownloadPlan, downloadProgressText,
  avatarInitial, adminChannelsOrdered, settingsInstantApply,
  PROFILE_IMAGE_SOURCE_MAX_BYTES, profileImageSourceCheck,
  decodedImageSizeCheck, imageHeaderSize, foldText, cutText,
  voiceStateLabel, normalizeSavedPins, savedPinFor, withSavedPin,
  isAnimatedImageName, toastIsImportant, toastEnqueue, calendarDayDiff,
  dateDividerKind, keyboardInsetPx, imageFallbackPlan, confirmDialogPlan,
  renderSignature } = api;

// --- qualidade da conexão ---
check("qualidade boa (ping baixo, sem perda)", classifyQuality(40, 0) === "good");
check("qualidade boa no limite (149ms / 1,9%)", classifyQuality(149, 1.9) === "good");
check("qualidade regular por ping (150ms)", classifyQuality(150, 0) === "warn");
check("qualidade regular por perda (2%)", classifyQuality(40, 2) === "warn");
check("qualidade ruim por ping (300ms)", classifyQuality(300, 0) === "bad");
check("qualidade ruim por perda (5%)", classifyQuality(40, 5) === "bad");
check("sem dados = neutro (null)", classifyQuality(null, null) === null);
check("só ping classifica", classifyQuality(500, null) === "bad" && classifyQuality(50, null) === "good");
check("só perda classifica", classifyQuality(null, 10) === "bad" && classifyQuality(null, 0) === "good");
check("tooltip com ping e perda", qualityTitle({ level: "warn", rttMs: 182.4, lossPct: 2.34 }).includes("ping 182 ms") &&
  qualityTitle({ level: "warn", rttMs: 182.4, lossPct: 2.34 }).includes("perda 2,3%"));
check("tooltip medindo sem dados", qualityTitle(null).includes("medindo"));

// --- resumo do getStats ---
const stats1 = summarizeStats([
  { type: "candidate-pair", nominated: true, state: "succeeded", currentRoundTripTime: 0.08 },
  { type: "inbound-rtp", kind: "audio", packetsReceived: 1000, packetsLost: 10 },
  { type: "inbound-rtp", kind: "video", packetsReceived: 500, packetsLost: 0 },
], null);
check("stats: RTT do candidate-pair em ms", Math.abs(stats1.rttMs - 80) < 0.01);
check("stats: perda acumulada inicial", Math.abs(stats1.lossPct - (10 / 1510) * 100) < 0.01);
const stats2 = summarizeStats([
  { type: "remote-inbound-rtp", roundTripTime: 0.25 },
  { type: "inbound-rtp", kind: "audio", packetsReceived: 1100, packetsLost: 30 },
  { type: "inbound-rtp", kind: "video", packetsReceived: 600, packetsLost: 0 },
], stats1.totals);
check("stats: RTT reserva do remote-inbound", Math.abs(stats2.rttMs - 250) < 0.01);
check("stats: perda é do intervalo (delta), não acumulada",
  Math.abs(stats2.lossPct - (20 / 220) * 100) < 0.01, String(stats2.lossPct));
const statsReset = summarizeStats([
  { type: "inbound-rtp", packetsReceived: 10, packetsLost: 0 },
], { lost: 999, received: 9999 });
check("stats: contadores resetados não geram perda negativa", statsReset.lossPct === 0);
check("stats: relatório vazio = sem dados",
  summarizeStats([], null).rttMs === null && summarizeStats([], null).lossPct === null);

// --- conflito de atalhos ---
check("conflito com o PTT detectado",
  shortcutConflict("KeyV", { "apertar para falar": "KeyV", "ensurdecer": "KeyD" }) === "apertar para falar");
check("conflito entre mutar e ensurdecer detectado",
  shortcutConflict("Mouse4", { "apertar para falar": "KeyV", "mutar/desmutar": "Mouse4" }) === "mutar/desmutar");
check("sem conflito passa", shortcutConflict("KeyM", { "apertar para falar": "KeyV" }) === null);
check("código vazio nunca conflita", shortcutConflict("", { x: "" }) === null);

// --- sons ---
check("som só com ligado + volume + interação",
  soundGate({ soundsEnabled: true, soundsVolume: 70 }, true) === true);
check("som desligado não toca", soundGate({ soundsEnabled: false, soundsVolume: 70 }, true) === false);
check("som volume zero não toca", soundGate({ soundsEnabled: true, soundsVolume: 0 }, true) === false);
check("som antes da 1ª interação não toca (autoplay)",
  soundGate({ soundsEnabled: true, soundsVolume: 70 }, false) === false);
check("padrões de som existem p/ todos os eventos",
  ["join", "leave", "mute", "unmute", "deafen", "undeafen", "mention", "message"]
    .every((k) => Array.isArray(SOUND_PATTERNS[k]) && SOUND_PATTERNS[k].length >= 1));
check("entrar sobe e sair desce",
  SOUND_PATTERNS.join[1] > SOUND_PATTERNS.join[0] && SOUND_PATTERNS.leave[1] < SOUND_PATTERNS.leave[0]);

// --- busca no canal ---
const msgs = [
  { id: "1", author: "Rafa", content: "bora jogar LOST ARK hoje?" },
  { id: "2", author: "Bia", content: "perdi a conexão de novo 😢" },
  { id: "3", author: "Caio", content: "<script>alert(1)</script> lost ark" },
  { id: "4", author: "Rafa", content: "conexao voltou, bora" },
];
check("busca ignora maiúsculas", searchMessages(msgs, "lost ark").length === 2);
check("busca ignora acentos", searchMessages(msgs, "conexao").length === 2);
check("busca acha pelo autor", searchMessages(msgs, "bia").length === 1);
check("busca curta demais não busca", searchMessages(msgs, "l").length === 0);
check("busca mais recentes primeiro", searchMessages(msgs, "lost ark")[0].id === "3");
const snippet = highlightSnippet("bora jogar LOST ARK hoje?", "lost");
check("trecho destaca o termo", snippet.includes("<mark>LOST</mark>"));
const xss = highlightSnippet("<script>alert(1)</script> lost", "lost");
check("trecho escapa HTML (sem XSS)", !xss.includes("<script>") && xss.includes("&lt;script&gt;"));
check("escapeHtml completo", escapeHtml(`<a href="x">'`) === "&lt;a href=&quot;x&quot;&gt;&#39;");

// --- contador de espectadores ---
const users = [
  { id: "a", watching: [] },
  { id: "b", watching: ["a"] },
  { id: "c", watching: ["a", "b"] },
  { id: "d" },
];
check("contador de espectadores", countWatchers(users, "a") === 2 && countWatchers(users, "b") === 1);
check("transmissor não conta a si mesmo",
  countWatchers([{ id: "a", watching: ["a"] }], "a") === 0);
check("sem espectadores = 0", countWatchers(users, "zzz") === 0);

// --- leva 2: validação de upload no cliente ---
check("upload png válido é imagem",
  validateUploadFile({ name: "print.png", size: 1000 }).ok &&
  validateUploadFile({ name: "print.png", size: 1000 }).kind === "image");
check("upload pdf/zip/txt/mp3/mp4 é arquivo",
  ["a.pdf", "a.zip", "a.txt", "a.mp3", "a.mp4"]
    .every((n) => validateUploadFile({ name: n, size: 10 }).kind === "file"));
check("upload exe/html/sem extensão recusado",
  !validateUploadFile({ name: "virus.exe", size: 10 }).ok &&
  !validateUploadFile({ name: "x.html", size: 10 }).ok &&
  !validateUploadFile({ name: "semext", size: 10 }).ok);
check("upload acima de 10 MB recusado com tamanho na mensagem",
  !validateUploadFile({ name: "grande.mp4", size: 11 * 1024 * 1024 }).ok &&
  validateUploadFile({ name: "grande.mp4", size: 11 * 1024 * 1024 }).error.includes("10 MB"));
check("upload vazio recusado", !validateUploadFile({ name: "a.png", size: 0 }).ok);
check("avatar: gif e pdf recusados, jpg passa, teto 1 MB",
  !validateUploadFile({ name: "f.gif", size: 10 }, true).ok &&
  !validateUploadFile({ name: "f.pdf", size: 10 }, true).ok &&
  validateUploadFile({ name: "f.jpg", size: 10 }, true).ok &&
  !validateUploadFile({ name: "f.jpg", size: 2 * 1024 * 1024 }, true).ok);
check("formatBytes legível",
  formatBytes(500) === "500 B" && formatBytes(2048) === "2,0 KB" &&
  formatBytes(5 * 1024 * 1024) === "5,0 MB");

// --- DM / status ---
check("rótulos de status",
  statusLabel("online") === "Online" && statusLabel("busy") === "Ocupado" &&
  statusLabel("invisible").includes("offline") && statusLabel("zzz") === "Online");

// --- emoji / soundboard embutidos ---
check("categorias de emoji com FST no topo",
  EMOJI_CATEGORIES[0].id === "fst" &&
  ["carinhas", "gestos", "coracoes", "objetos", "simbolos"]
    .every((id) => EMOJI_CATEGORIES.some((c) => c.id === id && c.emojis.length >= 8)));
check("seção FST tem os símbolos próprios",
  ["💀", "🔥", "👑"].every((e) => EMOJI_CATEGORIES[0].emojis.includes(e)));
check("soundboard tem os 8 sons que o servidor aceita",
  SOUNDBOARD_SOUNDS.map((x) => x.id).join(",") ===
  "buzina,palmas,vaia,sininho,erro,tambor,apito,risada");

// --- SDP estéreo ---
const sdp = [
  "v=0", "m=audio 9 UDP/TLS/RTP/SAVPF 111 126",
  "a=rtpmap:111 opus/48000/2", "a=fmtp:111 minptime=10;useinbandfec=1",
  "a=rtpmap:126 telephone-event/48000", "a=fmtp:126 0-13",
  "m=video 9 UDP/TLS/RTP/SAVPF 96", "a=rtpmap:96 VP8/90000",
].join("\r\n");
const munged = mungeOpusStereo(sdp);
check("SDP: opus ganha stereo=1 e sprop-stereo=1",
  munged.includes("a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;sprop-stereo=1"));
check("SDP: outras linhas intactas",
  munged.includes("a=fmtp:126 0-13") && munged.includes("a=rtpmap:96 VP8/90000"));
check("SDP: stereo antigo é substituído, não duplicado",
  (mungeOpusStereo(munged).match(/stereo=1/g) || []).length === 2);
check("SDP sem opus volta intacto",
  mungeOpusStereo("v=0\r\nm=video 9 x") === "v=0\r\nm=video 9 x" &&
  mungeOpusStereo(null) === null);


// --- atalhos globais do app de PC (desktop/) ---
check("global: ptt apertado vira ptt-press",
  parseGlobalShortcut("fst-global-ptt", { pressed: true }) === "ptt-press");
check("global: ptt solto vira ptt-release (pressed e down)",
  parseGlobalShortcut("fst-global-ptt", { pressed: false }) === "ptt-release" &&
  parseGlobalShortcut("fst-global-ptt", { down: false }) === "ptt-release");
check("global: mutar/ensurdecer sem detail",
  parseGlobalShortcut("fst-global-mute") === "mute-toggle" &&
  parseGlobalShortcut("fst-global-deafen", null) === "deafen-toggle");
check("global: forma genérica fst-global-shortcut",
  parseGlobalShortcut("fst-global-shortcut", { action: "ptt", pressed: true }) === "ptt-press" &&
  parseGlobalShortcut("fst-global-shortcut", { action: "mute" }) === "mute-toggle" &&
  parseGlobalShortcut("fst-global-shortcut", { action: "deafen" }) === "deafen-toggle");
check("global: evento/detail inválido é ignorado",
  parseGlobalShortcut("fst-global-ptt", {}) === null &&
  parseGlobalShortcut("fst-global-ptt", "sim") === null &&
  parseGlobalShortcut("outra-coisa", { pressed: true }) === null);
{
  const calls = [];
  let pttMode = true;
  const handle = createGlobalShortcutHandler({
    isPttMode: () => pttMode,
    pttPress: () => calls.push("press"),
    pttRelease: () => calls.push("release"),
    toggleMute: () => calls.push("mute"),
    toggleDeafen: () => calls.push("deafen"),
  });
  handle("fst-global-ptt", { pressed: true });
  handle("fst-global-ptt", { pressed: false });
  handle("fst-global-mute");
  handle("fst-global-deafen");
  check("global: tratador chama press/release/mute/deafen",
    calls.join(",") === "press,release,mute,deafen", calls.join(","));
  pttMode = false; // atividade de voz: PTT global não age, igual à tecla local
  const r = handle("fst-global-ptt", { pressed: true });
  handle("fst-global-mute");
  check("global: fora do modo PTT o apertar é ignorado, mutar continua",
    r === null && calls.join(",") === "press,release,mute,deafen,mute", calls.join(","));
}
check("global: app.js escuta os 4 eventos do desktop",
  ["fst-global-ptt", "fst-global-mute", "fst-global-deafen", "fst-global-shortcut"]
    .every((n) => app.includes('"' + n + '"')));

// --- leva 3: bitrate da live / ICE / dono / zumbi / bandeja ---
check("live: 1 espectador fica no preset (1080p60 = 8 Mbps)",
  screenBitrateForWatchers(8_000_000, 1) === 8_000_000 &&
  screenBitrateForWatchers(8_000_000, 0) === 8_000_000);
check("live: teto total ~12 Mbps dividido pelos espectadores",
  screenBitrateForWatchers(8_000_000, 2) === 6_000_000 &&
  screenBitrateForWatchers(8_000_000, 3) === 4_000_000 &&
  screenBitrateForWatchers(5_000_000, 9) === Math.floor(12_000_000 / 9));
check("live: piso de 800 kbps e nunca acima do preset",
  screenBitrateForWatchers(8_000_000, 50) === 800_000 &&
  screenBitrateForWatchers(1_200_000, 2) === 1_200_000 &&
  screenBitrateForWatchers(0, 3) === 0);
check("câmera: teto de 2,5 Mbps", CAMERA_MAX_BITRATE_BPS === 2_500_000);
check("ICE restart: backoff exponencial com teto e limite",
  iceRestartDelayMs(0) === 1000 && iceRestartDelayMs(1) === 2000 &&
  iceRestartDelayMs(3) === 8000 && iceRestartDelayMs(10) === 16000 &&
  ICE_RESTART_MAX_ATTEMPTS === 5);
check("banidos: normaliza campos e descarta lixo",
  JSON.stringify(normalizeBans([{ nick: "A", user_id: "1", at: 5 }, { name: "B", id: "2" }, null, "x"])) ===
  JSON.stringify([{ nick: "A", user_id: "1", at: 5 }, { nick: "B", user_id: "2", at: null }]) &&
  normalizeBans("nada").length === 0 && normalizeBans(null).length === 0);
check("registro do dono: normaliza campos alternativos",
  JSON.stringify(normalizeOwnerLog([{ at: 1, actor: "Rafa", action: "ban", target: "X" },
    { time: 2, by: "Rafa", acao: "kick", nick: "Y" }])) ===
  JSON.stringify([{ at: 1, actor: "Rafa", action: "ban", target: "X" },
    { at: 2, actor: "Rafa", action: "kick", target: "Y" }]) &&
  normalizeOwnerLog(undefined).length === 0);
check("zumbi: ping sem resposta por 2 ciclos fecha",
  isZombieConnection(100_000, 0, 30_000, 25_000) === true);
check("zumbi: ping respondido ou recente não fecha",
  isZombieConnection(100_000, 90_000, 30_000, 25_000) === false &&
  isZombieConnection(55_000, 0, 30_000, 25_000) === false &&
  isZombieConnection(100_000, 0, 0, 25_000) === false);
check("bandeja: só oculta ou sem foco",
  trayShouldNotify(true, true) === true && trayShouldNotify(false, false) === true &&
  trayShouldNotify(false, true) === false);
check("cliente: protocolos novos presentes no app.js",
  ['ownerAction("kick"', 'ownerAction("ban"', 'action: "unban"',
   'action: "list_bans"', 'action: "owner_log"', '"owner_bans"', '"owner_log"',
   '"avisar_bandeja"', '"devicechange"', "video.srcObject !== c.stream"]
    .every((n) => app.includes(n)));

// --- leva 4: código pessoal / mute do dono / volume até 200% ---
check("código pessoal: 4..64 sem controle",
  validPersonalCode("1234") && validPersonalCode("uma frase só minha") &&
  !validPersonalCode("123") && !validPersonalCode("") &&
  !validPersonalCode("x".repeat(65)) && !validPersonalCode("com\ncontrole"));
check("mute do dono silencia p/ ouvintes (mute e deafen)",
  isServerSilenced({ server_muted: true }) &&
  isServerSilenced({ server_deafened: true }) &&
  isServerSilenced({ afk_muted: true }) &&
  !isServerSilenced({ muted: true }) && !isServerSilenced(null) &&
  !isServerSilenced({}));
check("volume 100%: caminho de sempre, sem ganho",
  JSON.stringify(peerVolumePlan(100, 100)) ===
  JSON.stringify({ effective: 1, element: 1, gain: 0 }));
check("volume 50% da pessoa: elemento em 0,5",
  peerVolumePlan(100, 50).element === 0.5 && peerVolumePlan(100, 50).gain === 0);
check("volume 200%: elemento mudo + GainNode em 2",
  JSON.stringify(peerVolumePlan(100, 200)) ===
  JSON.stringify({ effective: 2, element: 0, gain: 2 }));
check("saída 50% x pessoa 200% = 100% efetivo (sem amplificar)",
  peerVolumePlan(50, 200).element === 1 && peerVolumePlan(50, 200).gain === 0);
check("acima do teto é cortado em 200%",
  peerVolumePlan(100, 999).gain === 2 && clampUserVolume(999) === 200 &&
  clampUserVolume(-5) === 0 && clampUserVolume("lixo") === 100);
check("ensurdecido/mutado pelo dono/tela oculta zeram tudo",
  peerVolumePlan(100, 200, { deafened: true }).effective === 0 &&
  peerVolumePlan(100, 200, { serverSilenced: true }).gain === 0 &&
  peerVolumePlan(100, 200, { screenHidden: true }).element === 0);
check("cliente: protocolos da leva 4 presentes no app.js",
  ['pin_code: state.pinCode', '"pin_update"', '"pin_updated"',
   '"owner_pins"', 'action: "reset_pin"', 'action: "list_pins"',
   '"X-FST-Pin"', "isServerSilenced(userById(peer.id))",
   'max="200"', "createMediaStreamSource",
   // pos-2.29 (24): SW registra ja, sem cache HTTP do worker
   'register("/sw.js", { updateViaCache: "none" })',
   "checkBtn.disabled"]
    .every((n) => app.includes(n)));

// --- painel do admin ---
check("uptime formatado (min/h/dia)",
  formatUptime(30_000) === "menos de 1min" &&
  formatUptime(5 * 60_000) === "5min" &&
  formatUptime((2 * 60 + 7) * 60_000) === "2h 7min" &&
  formatUptime((26 * 60 + 3) * 60_000) === "1d 2h 3min");
check("busca do registro ignora acento e exige todas as palavras",
  adminLogMatches({ actor: "Rafa", action: "ban", target_name: "João", detail: "spam no chat" }, "joao spam") &&
  adminLogMatches({ actor: "Rafa", action: "announce", detail: "reinício" }, "reinicio") &&
  !adminLogMatches({ actor: "Rafa", action: "ban", target_name: "João" }, "maria") &&
  adminLogMatches({ actor: "Rafa" }, ""));
check("rótulo da origem da senha (.bat manda / painel / nenhuma)",
  passwordSourceLabel({ defined: true, source: "env" }, "FST_SENHA").includes("FST_SENHA") &&
  passwordSourceLabel({ defined: true, source: "panel" }, "FST_SENHA").includes("hash") &&
  passwordSourceLabel({ defined: false, source: "none" }, "FST_SENHA").includes("Sem senha"));
check("cliente: protocolos do painel presentes no app.js",
  ['action: "admin_snapshot"', '"admin_snapshot"', '"admin_announcement"',
   '"admin_backup_token"', '"/api/admin/backup"', '"X-FST-Backup-Token"',
   'ownerAction("announce"', 'ownerAction("disconnect"',
   'ownerAction("create_channel"', '"set_server_password"',
   '"set_owner_password"', 'ownerAction("backup_token")',
   '$("btn-admin")', "adminIsOpen()"]
    .every((n) => app.includes(n)));

// --- cargos, boas-vindas e AFK ---
check("cor de cargo valida", validRoleColor("#f0b232") && validRoleColor("#FF0000"));
check("cor de cargo invalida recusada",
  !validRoleColor("red") && !validRoleColor("#fff") && !validRoleColor("#12345g") &&
  !validRoleColor("javascript:alert(1)") && !validRoleColor(""));
{
  const roles = [{ id: "r1", name: "Admin", color: "#ff0000" }];
  check("cargo pelo apelido sem caixa",
    roleForNameFrom(roles, { rafa: "r1" }, "Rafa")?.name === "Admin");
  check("sem cargo = null", roleForNameFrom(roles, {}, "Bia") === null);
  check("cargo apagado = null", roleForNameFrom([], { rafa: "r1" }, "Rafa") === null);
}
check("boas-vindas troca {nome}",
  welcomePreview("👋 {nome} chegou!", "Rafa") === "👋 Rafa chegou!");
check("boas-vindas troca {name}", welcomePreview("oi {name}", "Bia") === "oi Bia");
check("rotulo AFK 1 hora", afkMinutesLabel(60) === "1 hora");
check("rotulo AFK horas/minutos",
  afkMinutesLabel(120) === "2 horas" && afkMinutesLabel(45) === "45 minutos");


// --- formatação de texto segura (pacote 2.1.0) ---
check("formatacao: negrito/italico/sub/riscado",
  formatContent("**b** *i* _i2_ __u__ ~~s~~") ===
  "<b>b</b> <i>i</i> <i>i2</i> <u>u</u> <s>s</s>");
check("formatacao: HTML do usuario nunca vira tag (XSS)",
  !formatContent("<script>alert(1)</script>").includes("<script>") &&
  formatContent("<script>alert(1)</script>").includes("&lt;script&gt;") &&
  !formatContent('<img src=x onerror=alert(1)> **ok**').includes("<img src=x"));
check("formatacao: codigo inline nao formata dentro",
  formatContent("`**x** <b>`") ===
  '<code class="md-inline-code">**x** &lt;b&gt;</code>');
check("formatacao: bloco de codigo literal",
  formatContent("```js\nconst a = \"<b>\";\n```")
    .includes('<pre class="md-code"><code>const a = &quot;&lt;b&gt;&quot;;</code></pre>'));
check("formatacao: spoiler literal e clicavel",
  formatContent("||segredo **x**||").includes('data-spoiler tabindex="-1"') &&
  formatContent("||segredo **x**||").includes('aria-hidden="true">segredo **x**</span>'));
check("formatacao: citacao formata dentro",
  formatContent("> oi **forte**").includes(
    '<blockquote class="md-quote">oi <b>forte</b></blockquote>'));
check("formatacao: mencao e link continuam funcionando",
  formatContent("oi @Rafa https://example.com/a_b").includes(
    '<span class="mention">@Rafa</span>') &&
  formatContent("oi @Rafa https://example.com/a_b").includes(
    'href="https://example.com/a_b"'));
check("formatacao: link javascript nao vira link",
  !formatContent("[x](javascript:alert(1))").includes("<a "));
check("formatacao: snake_case nao vira italico",
  formatContent("a_b_c") === "a_b_c");
check("formatacao: aninhado simples",
  formatContent("**b *i* fim**") === "<b>b <i>i</i> fim</b>");
check("formatacao: :fst: continua logo",
  formatContent(":fst:").includes('class="inline-fst"'));

// --- autocompletar ---
check("autocomplete: mencao", (() => {
  const c = autocompleteContext("oi @Ra", 6);
  return c && c.kind === "mention" && c.query === "ra" && c.start === 3;
})());
check("autocomplete: canal", autocompleteContext("#ger", 4)?.kind === "channel");
check("autocomplete: emoji", autocompleteContext("oi :fog", 7)?.kind === "emoji");
check("autocomplete: comando so no inicio",
  autocompleteContext("/da", 3)?.kind === "command" &&
  autocompleteContext("oi /da", 6) === null);
check("autocomplete: hora nao dispara", autocompleteContext("12:30", 5) === null);
check("autocomplete: texto comum nao dispara",
  autocompleteContext("ola mundo", 9) === null);
check("comandos da casa listados",
  HOUSE_COMMANDS.map((c) => c.name).join(",") === "dado,moeda,flip,shrug,me,ajuda");
check("emoji pelo nome inclui fst e fogo",
  EMOJI_NAMES.fst === ":fst:" && EMOJI_NAMES.fogo === "🔥");
check("cliente: protocolos do pacote 2.1.0 presentes no app.js",
  ['"channels_updated"', '"rules_accept"', '"rules_accepted"',
   '"screen_preview"', "selectVoiceChat", "openProfileCard",
   "ownerAction(\"create_category\"", "ownerAction(\"move_channel\"",
   "ownerAction(\"set_rules\"", "ownerAction(\"set_channel_topic\"",
   '"/api/banner"', "applyA11y", "autocompleteKeydown", "formatContent"]
    .every((n) => app.includes(n)));

// --- permissões / castigo / cota (pacote 2.2.0) ---
check("permissoes: conjunto enxuto de 7",
  PERMISSION_DEFS.length === 7 &&
  PERMISSION_DEFS.map(([id]) => id).join(",") ===
  "view_private,delete_messages,pin_messages,move_voice,kick,timeout,manage_channels");
check("permissoes: dono pode tudo, sem cargo nada",
  hasPerm([], true, "kick") && !hasPerm([], false, "kick") &&
  hasPerm(["kick"], false, "kick") && !hasPerm(["kick"], false, "timeout") &&
  !hasPerm(null, false, "kick"));
check("permissoes: moderador = alguma permissao (ou dono)",
  isModeratorClient(["timeout"], false) && !isModeratorClient([], false) &&
  isModeratorClient([], true));
check("permissoes: regra de transicao detecta cargo com poder",
  anyRoleHasPerm([{ permissions: [] }, { permissions: ["pin_messages"] }], "pin_messages") &&
  !anyRoleHasPerm([{ permissions: [] }], "pin_messages") &&
  !anyRoleHasPerm([], "pin_messages"));
check("castigo: silencio p/ ouvintes so durante o prazo",
  isServerSilenced({ timeout_until_ms: 2000 }, 1000) &&
  !isServerSilenced({ timeout_until_ms: 500 }, 1000) &&
  !isServerSilenced({ timeout_until_ms: 0 }, 1000));
check("castigo: rotulo do tempo restante",
  timeoutRemainingLabel(1000 + 90_000, 1000) === "2 minuto(s)" &&
  timeoutRemainingLabel(1000 + 3 * 3600_000, 1000) === "3 hora(s)" &&
  timeoutRemainingLabel(1000 + 2 * 86400_000, 1000) === "2 dia(s)");
check("cota: percentual limitado a 100",
  quotaPercent(50, 100) === 50 && quotaPercent(150, 100) === 100 &&
  quotaPercent(10, 0) === 0);
check("cliente: protocolos do pacote 2.2.0 presentes no app.js",
  ['ownerAction("timeout"', 'ownerAction("untimeout"',
   'ownerAction("set_slowmode"', 'ownerAction("set_channel_privacy"',
   'ownerAction("disconnect_session"', 'ownerAction("set_automod"',
   'ownerAction("set_uploads_quota"', 'ownerAction("cleanup_orphans"',
   "my_permissions", "timeout_until_ms", "renderAdminSessions",
   "renderAdminAutomodUploads", "permCheckboxesHtml", "promptTimeout",
   "promptSlowmode", "promptChannelPrivacy"]
    .every((n) => app.includes(n)));


// --- pacote 2.3.0: jogo, chamada DM, push, RNNoise ---
check("jogo: duracao formatada",
  formatGameDuration(30_000) === "agora" &&
  formatGameDuration(5 * 60_000) === "há 5 min" &&
  formatGameDuration(65 * 60_000) === "há 1h05" &&
  formatGameDuration(120 * 60_000) === "há 2h");
check("jogo: rotulo manda sobre atividade e sala",
  presenceSubLabel({ game: "Rust", game_since_ms: 0, activity: "oi", status: "online" }, "Geral", 65 * 60_000) === "🎮 jogando Rust há 1h05" &&
  presenceSubLabel({ game: "", activity: "estudando", status: "online" }, "Geral", 0) === "estudando" &&
  presenceSubLabel({ game: "", activity: "", status: "online" }, "Geral", 0) === "🔊 Geral" &&
  presenceSubLabel({ game: "CS2", game_since_ms: 1000, status: "online" }, null, 2000) === "🎮 jogando CS2");
check("jogo: extras digitados",
  JSON.stringify(parseExtraGames("Valorant=VALORANT-Win64-Shipping.exe\nmeu-jogo")) ===
    JSON.stringify([{ name: "Valorant", process: "valorant-win64-shipping.exe" },
                    { name: "meu jogo", process: "meu-jogo.exe" }]) &&
  parseExtraGames("com|barra").length === 0 &&
  parseExtraGames("").length === 0);
check("push: chave vapid base64url ida e volta",
  arrayBufferToBase64Url(urlBase64ToUint8Array("aGVsbG8_").buffer) === "aGVsbG8_" &&
  urlBase64ToUint8Array("aGVsbG8").length === 5);
check("cliente: protocolos do pacote 2.3.0 presentes no app.js",
  ['"dm_call"', '"dm_call_accept"', '"dm_call_decline"', '"dm_call_cancel"',
   '"dm_call_end"', "handleDmCallEvent", "startDmCall", '"push_subscribe"',
   '"push_unsubscribe"', '"push_test"', "enablePush", "refreshPushStatus",
   '"game_presence"', "set_game_presence", "syncGamePresenceToApp",
   "createRnnoiseNode", "rnnoise-worklet.js", "rnnoise.wasm",
   "noiseStrong", "presenceSubLabel"]
    .every((n) => app.includes(n)));

// --- pacote 2.4.0: historico sob demanda, tela adaptativa, entradas ---
check("historico: merge sem duplicar e em ordem",
  JSON.stringify(mergeHistory(
    [{ id: "m3", timestamp: 30 }],
    [{ id: "m1", timestamp: 10 }, { id: "m2", timestamp: 20 }, { id: "m3", timestamp: 30 }]
  ).map((m) => m.id)) === JSON.stringify(["m1", "m2", "m3"]) &&
  mergeHistory([], []).length === 0 &&
  mergeHistory(null, [{ id: "a", timestamp: 1 }]).length === 1);
check("tela adaptativa: desce rapido, sobe devagar",
  nextScreenFactor(1, "bad", 0).factor === 0.7 &&
  nextScreenFactor(0.7, "bad", 0).factor === 0.45 &&
  nextScreenFactor(0.28, "bad", 0).factor === 0.28 &&
  nextScreenFactor(1, "warn", 0).factor === 0.7 &&
  nextScreenFactor(0.45, "good", 0).factor === 0.45 &&
  nextScreenFactor(0.45, "good", 1).factor === 0.7 &&
  nextScreenFactor(1, "good", 5).factor === 1 &&
  nextScreenFactor(0.7, null, 0).factor === 0.7);
check("tela adaptativa: bitrate por espectador com piso",
  screenBitrateForPeer(4_000_000, 1) === 4_000_000 &&
  screenBitrateForPeer(4_000_000, 0.45) === 1_800_000 &&
  screenBitrateForPeer(800_000, 0.28) === 250_000 &&
  screenBitrateForPeer(0, 0.5) === 0);
check("cliente: protocolos do pacote 2.4.0 presentes no app.js",
  ['"request_history"', '"request_dm_history"', '"history"', '"dm_history"',
   '"login_alert"', "history_meta", "loadedChannels", "loadedDms",
   "mergeHistory", "nextScreenFactor", "screenBitrateForPeer",
   "admin-logins", "login_history", "open_channel", "open_dm"]
    .every((n) => app.includes(n)));

// --- pacote 2.4.2: voltar p/ sala com live + YouTube fechado local ---
check("tela: presenca transmitindo sem trilha = previa + Assistir",
  screenCardShape({ isMe: false, presenceScreen: true, hasStream: false,
    notWatching: true, pending: false }) === "not");
check("tela: cliquei Assistir sem trilha = conectando (pending)",
  screenCardShape({ isMe: false, presenceScreen: true, hasStream: false,
    notWatching: false, pending: true }) === "pending");
check("tela: trilha chegou e nao assisto = previa + Assistir",
  screenCardShape({ isMe: false, presenceScreen: true, hasStream: true,
    notWatching: true, pending: false }) === "not");
check("tela: trilha chegou assistindo = video",
  screenCardShape({ isMe: false, presenceScreen: true, hasStream: true,
    notWatching: false, pending: true }) === "video");
check("tela: sem transmissao = avatar; minha tela = video",
  screenCardShape({ isMe: false, presenceScreen: false, hasStream: false,
    notWatching: false, pending: false }) === "avatar" &&
  screenCardShape({ isMe: true, presenceScreen: true, hasStream: true,
    notWatching: true, pending: false }) === "video");
// barra "esta compartilhando" e do Chrome/WebView2 (fora da pagina,
// sem API p/ suprimir): o parar mora no app e a dica manda Ocultar
check("tela: transmitindo, botao de tela vira Parar transmissao",
  screenButtonLabel({ sharing: true, canScreen: true }) ===
    "Parar transmissão" &&
  screenButtonLabel({ sharing: true, canScreen: false }) ===
    "Parar transmissão");
check("tela: sem transmitir, rotulo e Compartilhar/sem permissao",
  screenButtonLabel({ sharing: false, canScreen: true }) ===
    "Compartilhar tela" &&
  screenButtonLabel({ sharing: false, canScreen: false }) ===
    "Sem permissão de compartilhar tela nesta sala");
check("tela: dica da barrinha manda Ocultar e parar pelo app",
  screenBarHint().includes("Ocultar") &&
  screenBarHint().includes("Parar transmissão") &&
  screenBarHint().includes("sincroniza"));
check("tela: parar sincronizado (quadro, botao e barra do navegador)",
  app.includes('data-stop-live') &&
  app.includes('stopBtn.addEventListener("click", () => stopScreen(true))') &&
  app.includes("vtrack.onended = () => stopScreen(true)") &&
  app.includes("screenButtonLabel(") &&
  app.includes("screenBarHint()"));
check("youtube: fechado localmente nao carrega player",
  ytShouldLoadPlayer(false, true) === false &&
  ytShouldLoadPlayer(true, true) === true &&
  ytShouldLoadPlayer(true, false) === false &&
  ytShouldLoadPlayer(false, false) === false);
check("cliente: protocolos do pacote 2.4.2 presentes no app.js",
  ['"request_streams"', "requestStreamsFrom", "renegotiateWithPeer",
   "resetLiveWatchState", "pendingWatch", "screenCardShape",
   "destroyLocalYtPlayer", "createYtPlayer", "ytShouldLoadPlayer",
   "signalQueue", "unknownAudio", "streamsAnnounced"]
    .every((n) => app.includes(n)));
check("youtube: fechar destroi o iframe (nao so oculta)",
  app.includes("yt.player.destroy()") &&
  !app.includes("o áudio continua no seu volume"));

// pause/play rapido: eco so quando o evento repete o aplicado
check("yt eco: pausado aplicado, evento pausado na janela = eco",
  ytStateEventIsEcho(2, false, 2000, 1000) === true);
check("yt eco: pausado aplicado, pessoa soltou rapido = vale o clique",
  ytStateEventIsEcho(1, false, 2000, 1000) === false);
check("yt eco: tocando aplicado, pessoa pausou rapido = vale o clique",
  ytStateEventIsEcho(2, true, 2000, 1000) === false);
check("yt eco: fora da janela nunca e eco",
  ytStateEventIsEcho(2, false, 2000, 3000) === false);



// --- errinhos confirmados do cliente (voz/YT/chat) ---
check("mencao: @Rafael vale, @Rafael2 nao",
  mentionsName("oi @Rafael vem", "Rafael") &&
  !mentionsName("oi @Rafael2 vem", "Rafael") &&
  mentionsName("oi @Rafael2 vem", "Rafael2"));
check("mencao: e-mail e palavra colada nao contam",
  !mentionsName("manda p/ email@Rafael.com", "Rafael") &&
  !mentionsName("oi@Rafael", "Rafael") &&
  mentionsName("@Rafael. vem ca", "Rafael") &&
  mentionsName("(@rafael)", "Rafael"));
check("mencao: formatacao nao marca dominio de e-mail",
  !formatContent("email@Rafael.com").includes('class="mention"') &&
  formatContent("oi @Rafael.").includes('<span class="mention">@Rafael</span>.'));
check("yt ended: fora da janela e item novo reporta",
  ytEndedShouldReport({ now: 2000, applyingUntil: 1000, key: "i1", lastKey: null, hasPlayer: true }));
check("yt ended: dentro da janela/destroy/duplicado nao reporta",
  !ytEndedShouldReport({ now: 500, applyingUntil: 1000, key: "i1", lastKey: null, hasPlayer: true }) &&
  !ytEndedShouldReport({ now: 2000, applyingUntil: 1000, key: "i1", lastKey: null, hasPlayer: false }) &&
  !ytEndedShouldReport({ now: 2000, applyingUntil: 1000, key: "i1", lastKey: "i1", hasPlayer: true }));
check("cliente: YT seek pendente + controle otimista + trava skip/remove",
  ["yt.pendingSeek = {", "function sendYtControl", "yt.server.playing = action",
   "function lockYtActions", "unlockYtActions(false); // estado novo libera",
   "payload.item_id = current.id", "ytEndedShouldReport({"]
    .every((n) => app.includes(n)));
check("cliente: assistir pendente cancelavel e camera sem pendingWatch",
  ["data-cancel-watch", 'el.dataset.kind === "cam"',
   'layout.watchingScreens.delete(el.dataset.peer)']
    .every((n) => app.includes(n)));
// 2.40.6: 1o clique em Assistir so conectava e voltava p/ o
// botao (reclassify apagava o pendente antes do render, que
// tratava a live como nova sem clique). Pendente e consumido
// no render, abrindo focado de primeira.
check("2.40.6 assistir abre de primeira (pendente consumido no render)",
  !app.includes("if (peer.remote.screenStream) layout.pendingWatch.delete") &&
  !app.includes("if (peer.remote.camStream) layout.pendingCameraWatch.delete") &&
  app.includes("layout.pendingWatch.delete(c.peerId);") &&
  app.includes("trilha chegou p/ quem clicou Assistir") &&
  app.includes("syncWatchState();"));
check("2.40.6 assistir YouTube religa player suspenso e botao alterna",
  app.includes("yt.localSuspended = false;") &&
  app.includes("const toggleYt = () => {") &&
  app.includes('$("btn-yt").addEventListener("click", toggleYt)') &&
  app.includes('$("btn-yt-bar").addEventListener("click", toggleYt)'));
check("2.40.6 perfil salva ao sair do campo e ao fechar configuracoes",
  app.includes('opts.fromId !== "set-activity"') &&
  app.includes('opts.fromId !== "set-bio"') &&
  app.includes("Perfil salvo.") &&
  !app.includes('"set-nick", "set-activity", "set-bio"'));
check("2.40.6 trocar de sala nao fecha transmissao (join declara tela)",
  app.includes("camera: !!voice.camStream, screen: !!voice.screenStream"));
check("2.40.6 ctrl+v imagem com previa e confirmacao antes de enviar",
  app.includes("Enviar a imagem colada") &&
  app.includes("imageUrl: previewUrl") &&
  app.includes('id="confirm-image"') === false);
check("2.40.6 setinha FST abre menu sem fechar no mesmo clique",
  app.includes("#context-menu, #server-name, [data-member]") &&
  app.includes('label: "Menu do servidor"'));
check("2.40.6 canal de voz sem bolinha online/offline no ocupante",
  app.includes('<span class="avatar-wrap">${avatarHtml(u.name, "avatar", u.avatar)}</span>') &&
  (app.match(/avatarWithStatusHtml\(u\)/g) || []).length === 1);
check("cliente: join com geracao, camera/tela com trava e conferencia pos-await",
  ["voice.joinGen", "gen !== voice.joinGen", "voice.camOpening",
   "voice.screenOpening", "voice.joinGen !== gen"]
    .every((n) => app.includes(n)));
check("cliente: reconexao nao ressuscita, socket velho ignorado, hello unico",
  ["state.wantVoiceChannel = null; // sair (mesmo durante a queda)",
   "if (state.ws !== ws) return; // socket velho substituído",
   "if (state.helloSent && !force) return false",
   'lastWatchSent = ""; // sessão nova']
    .every((n) => app.includes(n)));
check("cliente: chamada DM por fase e call_id, reset na queda",
  ['dmCall.phase = "accepting"', "msg.call_id !== dmCall.id",
   "dmCallCancelPending", "else if (dmCall.phase) resetDmCall();"]
    .every((n) => app.includes(n)));
check("cliente: sinal so de quem esta na sala e ICE conta ao disparar",
  ["sender.voice_channel !== voice.channelId",
   "peer.pc.restartIce(); peer.iceRestartAttempts++;"]
    .every((n) => app.includes(n)));
check("cliente: AFK sem som entrar/sair, castigo fecha gate, mic desensurdece",
  ['voice.afkMuted && (name === "join" || name === "leave")',
   "state.myTimeout.until_ms > Date.now()) return false",
   "function toggleMute()"]
    .every((n) => app.includes(n)));
check("cliente: leaveVoice desmonta pipeline e timers",
  ["function teardownMicPipeline()", "destroyRnnoiseNode(voice.denoiseNode)",
   "clearTimeout(voice.pttReleaseTimer)", "clearInterval(voice.meterTimer)"]
    .every((n) => app.includes(n)));
check("cliente: chat so limpa se enviou, arquivos capturam destino, paste respeita modal",
  ["if (!sent) {", "const destDm = state.dmCurrent",
   "let sendingFiles = false", "const modalOpen ="]
    .every((n) => app.includes(n)));
check("cliente: typing por destino, busca limpa na DM, rascunho por destino",
  ["lastTypingSentByDest", "clearTimeout(searchTimer); // busca pendente",
   "const drafts = new Map()", "function restoreDraft()"]
    .every((n) => app.includes(n)));
check("cliente: historico em voo, placeholder some, dedup por id",
  ["state.historyRequests.has(key)", "msg-placeholder",
   "chanList.some((x) => x.id === m.id)", "dmList.some((x) => x.id === m.id)"]
    .every((n) => app.includes(n)));
check("cliente: codigo pessoal so grava apos pin_updated/welcome",
  ["let pendingPinUpdate = null", "function finishPinUpdate(confirmed)",
   "pendingLoginPin = state.pinCode"]
    .every((n) => app.includes(n)));
check("cliente: teste mic/camera com trava e geracao, admin fecha settings",
  ["micTestStarting", "testCamStarting", "gen !== testCamGen",
   "closeSettings(); // fecha de verdade"]
    .every((n) => app.includes(n)));
{
  const css = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8");
  check("css: chamada acima do admin e acoes em foco/toque",
    css.includes("#call-modal { z-index: 170; }") &&
    css.includes(".msg:focus-within .msg-actions") &&
    css.includes("@media (hover: none)"));
}


// --- pacote 2.5.0: reação otimista, editor, não-lidas, menções, prévia ---
{
  const base = [{ emoji: "👍", users: ["outro"] }];
  const added = optimisticReactions(base, "👍", "eu", true);
  check("reacao otimista: entra na hora sem mexer no original",
    added[0].users.join() === "outro,eu" && base[0].users.join() === "outro");
  const removed = optimisticReactions(added, "👍", "eu", false);
  check("reacao otimista: sai na hora", removed[0].users.join() === "outro");
  const fresh = optimisticReactions([], "🔥", "eu", true);
  check("reacao otimista: emoji novo nasce com 1",
    fresh.length === 1 && fresh[0].users.join() === "eu");
  check("reacao otimista: tirar a ultima some o chip",
    optimisticReactions(fresh, "🔥", "eu", false).length === 0);
  check("editor: Enter salva, Shift+Enter quebra, Esc cancela",
    editKeyAction("Enter", false) === "save" &&
    editKeyAction("Enter", true) === "newline" &&
    editKeyAction("Escape", false) === "cancel" &&
    editKeyAction("a", false) === null);
  const rs = normalizeReadState({
    channels: { geral: { id: "m1", ts: 10 }, ruim: "x" },
    dms: { bia: { id: "d1", ts: 20 } },
    mentions_ts: 100, mentions_read_ids: ["m9", 42],
  });
  check("read-state: normaliza marcadores e ids",
    rs.channels.geral.id === "m1" && !rs.channels.ruim &&
    rs.dms.bia.ts === 20 && rs.mentions_ts === 100 &&
    rs.mentions_read_ids.join() === "m9");
  check("read-state: lixo vira vazio",
    normalizeReadState(null).mentions_ts === null &&
    Object.keys(normalizeReadState("x").channels).length === 0);
  const markers = {};
  check("marcador: avanca e nao volta",
    advanceReadMarker(markers, "geral", { id: "m2", timestamp: 50 }) &&
    !advanceReadMarker(markers, "geral", { id: "m1", timestamp: 40 }) &&
    markers.geral.id === "m2");
  const items = [
    { message_id: "a", timestamp: 50 },
    { message_id: "b", timestamp: 150 },
    { message_id: "m9", timestamp: 200 },
  ];
  check("mencoes nao-lidas: relogio + ids lidos",
    countUnreadMentions(items, rs) === 1 &&
    countUnreadMentions(items, normalizeReadState(null)) === 3);
  check("badge: teto 99+",
    unreadBadgeLabel(3) === "3" && unreadBadgeLabel(150) === "99+" &&
    unreadBadgeLabel(0) === "0");
  const card = linkPreviewCardHtml({
    url: "https://example.com/pagina", domain: "example.com",
    title: "<script>alert(1)</script>", description: "desc & tal",
    image: "https://example.com/capa.png",
  });
  check("previa: cartao escapa titulo/descricao e imagem lazy no-referrer",
    card.includes("&lt;script&gt;") && !card.includes("<script>") &&
    card.includes("desc &amp; tal") &&
    card.includes('loading="lazy"') && card.includes('referrerpolicy="no-referrer"') &&
    card.includes('rel="noopener noreferrer"'));
  check("previa: url perigosa ou sem titulo nao vira cartao",
    linkPreviewCardHtml({ url: "javascript:alert(1)", title: "x" }) === "" &&
    linkPreviewCardHtml({ url: "https://example.com", title: "  " }) === "" &&
    linkPreviewCardHtml(null) === "");
  const app250 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
  check("cliente 2.5.0: protocolos e travas presentes",
    ["request_mentions", "read_state: readState", "fst-read-state-v1",
     "pendingReactions.has(key)", "clearPendingReactions(m.id)",
     "dm_message_updated", "linkPreviewCardHtml(m.link_preview)",
     "visibilitychange", "noteMentionArrival(m, callKind)",
     'ownerAction("set_link_preview"']
      .every((n) => app250.includes(n)));
  const html250 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  check("cliente 2.5.0: botao/painel de mencoes e interruptor no admin",
    ["btn-mentions", "mentions-panel", "mentions-count",
     "admin-link-preview-enabled", "admin-link-preview-save"]
      .every((n) => html250.includes(n)));
}

// --- pacote 2.6.0 ---
{
  // item 35: perda na direção do espectador (remote-inbound), não a
  // do que eu recebo (inbound alto não pode derrubar minha tela)
  const reports = [
    { type: "outbound-rtp", id: "out-tela", kind: "video",
      trackId: "tela1", packetsSent: 1000 },
    { type: "outbound-rtp", id: "out-cam", kind: "video",
      trackId: "cam1", packetsSent: 500 },
    { type: "remote-inbound-rtp", id: "ri-tela", kind: "video",
      localId: "out-tela", packetsLost: 50, fractionLost: 0.05 },
    { type: "remote-inbound-rtp", id: "ri-cam", kind: "video",
      localId: "out-cam", packetsLost: 400, fractionLost: 0.8 },
    { type: "inbound-rtp", id: "in-video", kind: "video",
      packetsReceived: 100, packetsLost: 900 },
  ];
  const out = summarizeOutboundVideoLoss(reports, null, "tela1");
  check("2.6.0 adaptacao: perda do espectador da tela, ignora camera/inbound",
    Math.abs(out.lossPct - 5) < 0.01, JSON.stringify(out));
  const delta = summarizeOutboundVideoLoss(
    reports.map((r) => r.id === "out-tela" ? { ...r, packetsSent: 2000 }
      : r.id === "ri-tela" ? { ...r, packetsLost: 60 } : r),
    out.totals, "tela1");
  check("2.6.0 adaptacao: delta entre amostras (10/1000 = 1%)",
    Math.abs(delta.lossPct - 1) < 0.01, JSON.stringify(delta));
  check("2.6.0 adaptacao: sem relato do receptor, sem chute",
    summarizeOutboundVideoLoss(
      [{ type: "inbound-rtp", kind: "video", packetsLost: 99 }],
      null, "tela1").lossPct === null);
  check("2.6.0 adaptacao: fractionLost vira porcentagem",
    summarizeOutboundVideoLoss([
      { type: "outbound-rtp", id: "o", kind: "video", trackId: "t",
        packetsSent: 0 },
      { type: "remote-inbound-rtp", kind: "video", localId: "o",
        fractionLost: 0.25 },
    ], null, "t").lossPct === 25);

  // item 30: quem recebe tela/camera
  const viewer = { id: "b", watching: ["me"], watching_cameras: [] };
  const camViewer = { id: "c", watching: [], watching_cameras: ["me"] };
  check("2.6.0 envio: tela so p/ quem clicou Assistir",
    wantsMyScreen(viewer, "me") && !wantsMyScreen(camViewer, "me") &&
    !wantsMyScreen({ id: "me", watching: ["me"] }, "me"));
  check("2.6.0 envio: camera so p/ quem ve o quadro",
    wantsMyCamera(camViewer, "me") && !wantsMyCamera(viewer, "me"));
  check("2.6.0 envio: plano 0 assistindo = 0 video",
    JSON.stringify(outgoingVideoPlan({ hasScreen: true, hasCamera: true,
      wantsScreen: false, wantsCamera: false })) ===
      JSON.stringify({ screen: false, camera: false }) &&
    outgoingVideoPlan({ hasScreen: true, hasCamera: false,
      wantsScreen: true, wantsCamera: true }).screen === true);
  const users = [
    { id: "me", voice_channel: "voz", screen: true, camera: true },
    { id: "a", voice_channel: "voz", screen: true, camera: true },
    { id: "b", voice_channel: "voz", screen: true, camera: false },
    { id: "c", voice_channel: "outra", screen: true, camera: true },
  ];
  const lists = watchListsFor(users, "me", "voz",
    new Set(["b:screen:pending"]), false);
  check("2.6.0 envio: listas tela=clicada, camera=grade, fora da sala nao",
    JSON.stringify(lists.watching) === '["a"]' &&
    JSON.stringify(lists.watchingCameras) === '["a"]',
    JSON.stringify(lists));
  check("2.6.0 envio: no AFK nao assisto nada",
    watchListsFor(users, "me", "voz", new Set(), true)
      .watchingCameras.length === 0);

  // itens 39/36/16
  check("2.6.0 afk: soundboard barrado no AFK/ensurdecido/desligado",
    canHearSoundboard({ enabled: true, volume: 0.5 }) === true &&
    canHearSoundboard({ enabled: true, volume: 0.5, afkMuted: true }) === false &&
    canHearSoundboard({ enabled: true, volume: 0.5, deafened: true }) === false &&
    canHearSoundboard({ enabled: false, volume: 0.5 }) === false);
  check("2.6.0 eco: aviso so com audio do sistema",
    screenEchoWarning(true).includes("eco") && screenEchoWarning(false) === "");
  check("2.6.0 painel: card de castigos le active_timeouts",
    activeTimeoutsCount({ active_timeouts: 3 }) === 3 &&
    activeTimeoutsCount({ timeouts: 2 }) === 2 &&
    activeTimeoutsCount(null) === 0);

  // item 15: chave estavel + decisao de restaurar
  check("2.6.0 admin: chaves por id/cargo/pessoa/canal",
    adminEditKey({ id: "admin-new-category-name" }) ===
      "id:admin-new-category-name" &&
    adminEditKey({ roleId: "r1", field: "name" }) === "role:r1:name" &&
    adminEditKey({ roleId: "r1", perm: "kick" }) === "role-perm:r1:kick" &&
    adminEditKey({ personName: "Ze", field: "role" }) === "person:Ze:role" &&
    adminEditKey({}) === null);
  check("2.6.0 admin: restaura edicao, limpa quando servidor alcanca",
    adminRestoreDecision({ value: "Novo", checked: false },
      { value: "Velho", checked: false }).restore === true &&
    adminRestoreDecision({ value: "Novo", checked: false },
      { value: "Novo", checked: false }).keepDirty === false &&
    adminRestoreDecision({ value: "", checked: true },
      { value: "", checked: false }).restore === true);

  // itens 7/40
  check("2.6.0 sessao: plano de revogacao limpa a credencial certa",
    sessionRevokedPlan("password_changed").clearSenha === true &&
    sessionRevokedPlan("owner_password_changed").clearDonoSenha === true &&
    sessionRevokedPlan("pin_changed").clearPin === true &&
    sessionRevokedPlan("device_secret_reset").clearSenha === false);
  const iphone = mobileVoiceSupport({
    userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0)",
    hasDisplayMedia: false, hasWakeLock: false, hasMediaSession: true,
  });
  check("2.6.0 celular: iPhone sem tela + aviso de suspensao",
    iphone.isIOS && !iphone.canShareScreen && iphone.warnings.length === 2);
  const android = mobileVoiceSupport({
    userAgent: "Mozilla/5.0 (Linux; Android 14)",
    hasDisplayMedia: true, hasWakeLock: true, hasMediaSession: true,
  });
  check("2.6.0 celular: android com wake lock/mediasession sem aviso",
    android.canShareScreen && android.hasWakeLock &&
    android.warnings.length === 0);
  check("2.6.0 celular: mediasession reflete voz/mudo",
    mediaSessionPlan(true, true, "Geral", "FST").title.includes("mutado") &&
    mediaSessionPlan(false, false).playbackState === "none");

  // protocolos/travas no cliente
  const app260 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
  check("cliente 2.6.0: segredo, TURN pos-login, revogacao, envio gated",
    ["device_secret: myDeviceSecret", "fst-device-secret",
     "X-FST-Device-Secret", "storeDeviceIdentity(msg.user_id",
     "msg.ice_servers", 'case "session_revoked"',
     "watching_cameras: watchingCameras", "syncOutgoingVideoAll()",
     "summarizeOutboundVideoLoss(", "screenEchoWarning(",
     "canHearSoundboard({", "wakeLock.request", "mediaSession",
     "captureAdminEdits()", "restoreAdminEdits(edits)",
     "activeTimeoutsCount(o)", "reset_device_secret",
     "pendingCameraWatch"]
      .every((n) => app260.includes(n)));
  const html260 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  check("cliente 2.6.0: dica de eco no audio da tela",
    html260.includes("Atenção ao eco"));
}


// --- pacote 2.7.0 (chat): caixa, rolagem, DM, restore, rascunho ---
{
  // 17) caixa multilinha
  check("2.7.0 caixa: Enter envia, Shift+Enter quebra, Esc fecha",
    composerKeyAction("Enter", false, false) === "send" &&
    composerKeyAction("Enter", true, false) === "newline" &&
    composerKeyAction("Escape", false, false) === "escape" &&
    composerKeyAction("a", false, false) === null);
  check("2.7.0 caixa: IME compondo nao envia no Enter",
    composerKeyAction("Enter", false, true) === null &&
    composerKeyAction("Escape", false, true) === null);
  check("2.7.0 caixa: altura cresce ate o teto de 160px",
    COMPOSER_MAX_HEIGHT === 160 &&
    composerHeight(36) === 36 && composerHeight(160) === 160 &&
    composerHeight(900) === 160 && composerHeight(0) === 0 &&
    composerHeight("lixo") === 0);

  // 18/19) rolagem preservada e mensagem nova sem arrastar
  check("2.7.0 rolagem: perto do fim dentro do limiar de 120px",
    isNearBottom({ scrollHeight: 1000, scrollTop: 500, clientHeight: 400 }) &&
    isNearBottom({ scrollHeight: 1000, scrollTop: 480, clientHeight: 400 }) &&
    !isNearBottom({ scrollHeight: 1000, scrollTop: 479, clientHeight: 400 }) &&
    isNearBottom({ scrollHeight: 300, scrollTop: 0, clientHeight: 400 }));
  check("2.7.0 rolagem: so rola perto do fim ou mensagem propria",
    shouldAutoScroll({ nearBottom: true, mine: false }) &&
    shouldAutoScroll({ nearBottom: false, mine: true }) &&
    !shouldAutoScroll({ nearBottom: false, mine: false }));
  check("2.7.0 rolagem: rotulo do botao de novas mensagens",
    newMessagesLabel(1) === "1 nova mensagem ↓" &&
    newMessagesLabel(3) === "3 novas mensagens ↓" &&
    newMessagesLabel(0) === "0 novas mensagens ↓");
  check("2.7.0 rolagem: ancora mantem a mensagem visivel no lugar",
    anchoredScrollTop(500, 10, 60) === 550 &&
    anchoredScrollTop(500, 60, 10) === 450 &&
    anchoredScrollTop(500, 10, 10) === 500);
  check("2.7.0 spoiler: chave estavel por mensagem/posicao/conteudo",
    spoilerKey("m1", 0, "segredo") === spoilerKey("m1", 0, "segredo") &&
    spoilerKey("m1", 0, "segredo") !== spoilerKey("m1", 1, "segredo") &&
    spoilerKey("m1", 0, "segredo") !== spoilerKey("m1", 0, "outro") &&
    spoilerKey("m1", 0, "segredo") !== spoilerKey("m2", 0, "segredo"));

  // 20/25) DM completa + quem reagiu
  check("2.7.0 dm: reconhece DM e o outro lado sem caixa",
    isDmMessage({ from: "Rafa", to: "Bia" }) &&
    !isDmMessage({ channel_id: "geral", author: "Rafa" }) &&
    dmOtherNick({ from: "Rafa", to: "Bia" }, "rafa") === "Bia" &&
    dmOtherNick({ from: "Bia", to: "Rafa" }, "Rafa") === "Bia");
  check("2.7.0 dm: autor unificado canal/DM",
    messageAuthorId({ author_id: "a" }) === "a" &&
    messageAuthorId({ from_id: "b" }) === "b" &&
    messageAuthorName({ author: "Rafa" }) === "Rafa" &&
    messageAuthorName({ from: "Bia" }) === "Bia");
  check("2.7.0 reacao: quem reagiu com apelidos",
    reactionWhoLabel({ users: ["1", "2"], names: ["Rafa", "Bia"] }) === "Rafa, Bia");
  check("2.7.0 reacao: legado sem nome vira contagem",
    reactionWhoLabel({ users: ["1", "2", "3"], names: ["", "", ""] }) === "3 pessoa(s)" &&
    reactionWhoLabel({ users: ["1", "2"] }) === "2 pessoa(s)");
  check("2.7.0 reacao: misto apelido + legado, e vazio",
    reactionWhoLabel({ users: ["1", "2", "3"], names: ["", "Caio", ""] }) ===
      "Caio, 2 pessoa(s)" &&
    reactionWhoLabel({ users: [], names: [] }) === "ninguém" &&
    reactionWhoLabel(null) === "ninguém");
  {
    const legado = [{ emoji: "👍", users: ["outro1", "outro2"], names: [] }];
    const comigo = optimisticReactions(legado, "👍", "eu", true, "Rafa");
    check("2.7.0 reacao otimista: names paralelo, legado ganha vazio",
      comigo[0].users.join() === "outro1,outro2,eu" &&
      JSON.stringify(comigo[0].names) === JSON.stringify(["", "", "Rafa"]) &&
      reactionWhoLabel(comigo[0]) === "Rafa, 2 pessoa(s)");
    const semMim = optimisticReactions(comigo, "👍", "eu", false, "Rafa");
    check("2.7.0 reacao otimista: tirar remove users e names juntos",
      semMim[0].users.join() === "outro1,outro2" &&
      JSON.stringify(semMim[0].names) === JSON.stringify(["", ""]));
  }

  // 27) rascunho persistido: tetos, poda, vazio fora
  {
    const norm = normalizeDrafts({ v: 1, drafts: {
      "chan:geral": { text: "oi", at: 10 },
      "dm:bia": { text: "   ", at: 20 },
      "chan:sumiu": { text: "velho", at: 5 },
      "voice:sala": "texto puro",
    } }, ["chan:geral", "dm:bia", "voice:sala"]);
    check("2.7.0 rascunho: poda destino inexistente e vazio",
      Object.keys(norm).sort().join() === "chan:geral,voice:sala" &&
      norm["voice:sala"].text === "texto puro");
    const muitos = {};
    for (let i = 0; i < DRAFTS_MAX_ENTRIES + 20; i++)
      muitos["chan:c" + i] = { text: "x", at: i };
    const cortado = normalizeDrafts({ drafts: muitos });
    check("2.7.0 rascunho: teto de entradas fica com os recentes",
      Object.keys(cortado).length === DRAFTS_MAX_ENTRIES &&
      !!cortado["chan:c" + (DRAFTS_MAX_ENTRIES + 19)] &&
      !cortado["chan:c0"]);
    const grande = normalizeDrafts({ drafts: {
      "chan:a": { text: "y".repeat(DRAFT_MAX_CHARS + 500), at: 1 } } });
    check("2.7.0 rascunho: teto de caracteres por rascunho",
      grande["chan:a"].text.length === DRAFT_MAX_CHARS);
    check("2.7.0 rascunho: lixo vira vazio",
      Object.keys(normalizeDrafts(null)).length === 0 &&
      Object.keys(normalizeDrafts("x")).length === 0 &&
      Object.keys(normalizeDrafts({ drafts: { a: 42 } })).length === 0);
  }

  // 21) restore sem perder texto
  check("2.7.0 restore: mesmo destino e caixa vazia devolve o texto",
    restoreDecision({ content: "oi", currentKey: "chan:a",
      restoreKey: "chan:a", currentValue: "" }).action === "fill-current" &&
    restoreDecision({ content: "oi", currentKey: "chan:a",
      restoreKey: "chan:a", currentValue: "oi" }).action === "fill-current");
  check("2.7.0 restore: ja digitou outra coisa, junta sem perder",
    JSON.stringify(restoreDecision({ content: "recusado",
      currentKey: "chan:a", restoreKey: "chan:a",
      currentValue: "novo texto" })) ===
    JSON.stringify({ action: "merge-current",
                     text: "novo texto\nrecusado" }));
  check("2.7.0 restore: outro destino vira rascunho dele",
    restoreDecision({ content: "oi", currentKey: "chan:b",
      restoreKey: "dm:bia", currentValue: "digitando",
      existingDraft: "" }).action === "save-draft");
  check("2.7.0 restore: rascunho diferente nao e sobrescrito, junta",
    JSON.stringify(restoreDecision({ content: "recusado",
      currentKey: "chan:b", restoreKey: "dm:bia",
      existingDraft: "rascunho dela" })) ===
    JSON.stringify({ action: "merge-draft",
                     text: "rascunho dela\nrecusado" }));
  check("2.7.0 restore: ja postou ou ja guardado nao duplica",
    restoreDecision({ content: "oi", currentKey: "chan:a",
      restoreKey: "chan:a", currentValue: "",
      alreadyPosted: true }).action === "ignore-posted" &&
    restoreDecision({ content: "oi", currentKey: "chan:a",
      restoreKey: "chan:a", currentValue: "oi\noutra" }).action ===
      "already-current" &&
    restoreDecision({ content: "oi", currentKey: "chan:b",
      restoreKey: "dm:bia", existingDraft: "oi" }).action ===
      "already-draft" &&
    restoreDecision({ content: "  ", currentKey: "chan:a",
      restoreKey: "chan:a" }).action === "ignore-empty");

  // protocolos/travas no cliente
  const app270 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
  check("cliente 2.7.0: eventos DM completos presentes",
    ['"dm_reaction"', '"dm_edit_message"', '"dm_delete_message"',
     '"dm_pin_message"', '"dm_unpin_message"', '"search_dm"',
     '"dm_message_deleted"', '"dm_pins_updated"', '"dm_search_results"',
     "msg.dm_pins", "state.dmPins", "dmPinsFor(", "updatePinsUi()"]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0: restore, rascunho persistido e caixa multilinha",
    ["applyRestore(msg.restore)", "restoreDecision({",
     "pendingReplyByDest", '"fst-drafts-v1"', "normalizeDrafts(",
     "pruneDraftsToKnown()", "draftIndicatorHtml(", "updateDraftIndicators()",
     "composerKeyAction(e.key", "e.isComposing", "resizeComposer()",
     "saveDraft(); // rascunho persistido"]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0: rolagem, spoiler, edicao e quem reagiu",
    ["captureScrollState()", "restoreScrollState(capScroll)",
     "captureOpenEditor()", "restoreOpenEditor(capEditor",
     "revealedSpoilers", "spoilerKey(m.id, index",
     "newMessagesCount", "updateNewMessagesButton()",
     "reactionWhoLabel(r)", "data-who=", "aria-label=",
     "longPressed", "}, 500);", "rememberAttachmentDims("]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0: reply na DM no texto e no anexo",
    (app270.match(/payload\.reply_to_id = replyingTo\.id/g) || []).length >= 1 &&
    app270.includes("isDmMessage(replyingTo)"));
  const html270 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  check("cliente 2.7.0: textarea rows=1 e botao de novas mensagens",
    html270.includes('<textarea id="msg-input" rows="1"') &&
    html270.includes('id="new-messages-btn"') &&
    html270.includes("Novas mensagens ↓") &&
    !html270.includes('<input id="msg-input"'));
  const css270 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8");
  check("css 2.7.0: caixa com teto, botao flutuante, ✏️ e imagem reservada",
    css270.includes("max-height: 160px") &&
    css270.includes("#new-messages-btn") &&
    css270.includes(".draft-indicator") &&
    css270.includes("aspect-ratio: 4 / 3") &&
    css270.includes(".link-preview-img"));

  // 26) responder avisa o autor: author_id, citacao antiga, sistema
  check("2.7.0 social reply: author_id igual ao meu avisa",
    replyTargetsMe({ author: "Rafa", author_id: "u1" }, "Rafa", "u1") &&
    !replyTargetsMe({ author: "Bia", author_id: "u2" }, "Rafa", "u1"));
  check("2.7.0 social reply: citacao antiga sem author_id vale pelo apelido",
    replyTargetsMe({ author: "rafa" }, "Rafa", "u1") &&
    replyTargetsMe({ author: "Rafa", author_id: "" }, "Rafa", "u1") &&
    !replyTargetsMe({ author: "Bia" }, "Rafa", "u1"));
  check("2.7.0 social reply: com author_id de outro, apelido nao basta",
    !replyTargetsMe({ author: "Rafa", author_id: "u-outro" }, "Rafa", "u1"));
  check("2.7.0 social reply: sistema nunca e alvo",
    !replyTargetsMe({ author: "Sistema", author_id: "fst-system" }, "Sistema", "u1") &&
    !replyTargetsMe({ author: "Sistema" }, "Sistema", "u1") &&
    !replyTargetsMe(null, "Rafa", "u1"));
  check("2.7.0 social reply: kind reply uma vez so, mesmo com @ junto",
    messageCallKind({ author: "Bia", author_id: "u2", content: "@Rafa olha",
      reply_to: { author: "Rafa", author_id: "u1" } }, "Rafa", "u1") === "reply" &&
    messageCallKind({ author: "Bia", author_id: "u2", content: "olha isso",
      reply_to: { author: "Rafa", author_id: "u1" } }, "Rafa", "u1") === "reply");
  check("2.7.0 social reply: so @ e mention; comum e null",
    messageCallKind({ author: "Bia", author_id: "u2", content: "oi @Rafa" },
      "Rafa", "u1") === "mention" &&
    messageCallKind({ author: "Bia", author_id: "u2", content: "oi gente" },
      "Rafa", "u1") === null &&
    messageCallKind({ author: "Bia", author_id: "u2", content: "oi @Rafa2" },
      "Rafa", "u1") === null);
  check("2.7.0 social reply: minha mensagem nao me chama (nem auto-resposta)",
    messageCallKind({ author: "Rafa", author_id: "u1", content: "@Rafa eu",
      reply_to: { author: "Rafa", author_id: "u1" } }, "Rafa", "u1") === null &&
    messageCallKind({ author: "Rafa", content: "@Rafa legado" },
      "Rafa", "u1") === null);
  check("2.7.0 social reply: sistema mencionando continua mention",
    messageCallKind({ author: "Sistema", author_id: "fst-system",
      content: "bem-vindo @Rafa", system: true }, "Rafa", "u1") === "mention");

  // 28) silenciar canal/pessoa + so-mencoes: normalizacao e decisao
  {
    const prefs = normalizeNotifyPrefs({
      muted_channels: ["geral", "geral", " com espaco ", "", "x".repeat(65), "jogos"],
      mentions_only_channels: ["geral", "avisos"],
      muted_users: ["Bia", "bia", "Rafa", "  Caio  ", ""],
    }, "Rafa");
    check("2.7.0 social silencio: normaliza, dedup, silenciado vence, sem eu",
      JSON.stringify(prefs.muted_channels) === JSON.stringify(["geral", "jogos"]) &&
      JSON.stringify(prefs.mentions_only_channels) === JSON.stringify(["avisos"]) &&
      JSON.stringify(prefs.muted_users) === JSON.stringify(["Bia", "Caio"]));
    check("2.7.0 social silencio: lixo vira estado vazio",
      JSON.stringify(normalizeNotifyPrefs(null)) ===
        JSON.stringify({ muted_channels: [], mentions_only_channels: [],
                         muted_users: [] }) &&
      JSON.stringify(normalizeNotifyPrefs("x", "Rafa").muted_users) === "[]");
    const muitos = { muted_channels: [], muted_users: [] };
    for (let i = 0; i < NOTIFY_MAX_CHANNELS + 30; i++)
      muitos.muted_channels.push("c" + i);
    for (let i = 0; i < NOTIFY_MAX_USERS + 30; i++)
      muitos.muted_users.push("user" + i);
    const cortado = normalizeNotifyPrefs(muitos, "Rafa");
    check("2.7.0 social silencio: tetos 100 canais / 200 pessoas",
      cortado.muted_channels.length === NOTIFY_MAX_CHANNELS &&
      cortado.muted_users.length === NOTIFY_MAX_USERS);
    check("2.7.0 social silencio: igualdade sem depender de ordem/caixa",
      notifyPrefsEqual(
        { muted_channels: ["b", "a"], muted_users: ["Bia"] },
        { muted_channels: ["a", "b"], muted_users: ["bia"] }) &&
      !notifyPrefsEqual({ muted_channels: ["a"] }, { muted_channels: ["b"] }));
  }
  {
    let prefs = normalizeNotifyPrefs(null, "Rafa");
    prefs = withChannelNotifyMode(prefs, "geral", "muted");
    check("2.7.0 social silencio: modo muted entra na lista certa",
      channelNotifyMode(prefs, "geral") === "muted" &&
      prefs.muted_channels.includes("geral"));
    prefs = withChannelNotifyMode(prefs, "geral", "mentions");
    check("2.7.0 social silencio: trocar p/ so-mencoes sai do silenciado",
      channelNotifyMode(prefs, "geral") === "mentions" &&
      !prefs.muted_channels.includes("geral") &&
      prefs.mentions_only_channels.includes("geral"));
    prefs = withChannelNotifyMode(prefs, "geral", "all");
    check("2.7.0 social silencio: avisar tudo limpa as duas listas",
      channelNotifyMode(prefs, "geral") === "all" &&
      !prefs.muted_channels.length && !prefs.mentions_only_channels.length);
    const antes = normalizeNotifyPrefs({ muted_channels: ["a"] }, "Rafa");
    const depois = withChannelNotifyMode(antes, "b", "muted");
    check("2.7.0 social silencio: mudanca e imutavel (original intacto)",
      antes.muted_channels.join() === "a" &&
      depois.muted_channels.join() === "a,b");
  }
  {
    let prefs = withToggledMutedUser(null, "Bia", "Rafa");
    check("2.7.0 social silencio: silenciar pessoa sem caixa",
      isUserMuted(prefs, "bia") && isUserMuted(prefs, "BIA") &&
      !isUserMuted(prefs, "Caio"));
    prefs = withToggledMutedUser(prefs, "BIA", "Rafa");
    check("2.7.0 social silencio: dessilenciar pessoa",
      !isUserMuted(prefs, "Bia") && !prefs.muted_users.length);
    const eu = withToggledMutedUser(prefs, "rafa", "Rafa");
    check("2.7.0 social silencio: nao silencia a si mesmo",
      !isUserMuted(eu, "Rafa") && notifyPrefsEqual(eu, prefs));
  }
  {
    const prefs = { muted_channels: ["geral"],
      mentions_only_channels: ["avisos"], muted_users: ["Bia"] };
    const dec = (channelId, author, direct) =>
      notifyDecision({ prefs, channelId, author, direct }).alert;
    check("2.7.0 social silencio: canal silenciado nem mencao/resposta avisa",
      !dec("geral", "Caio", false) && !dec("geral", "Caio", true));
    check("2.7.0 social silencio: so-mencoes cala comum, avisa direto",
      !dec("avisos", "Caio", false) && dec("avisos", "Caio", true));
    check("2.7.0 social silencio: pessoa silenciada nao avisa em canal nem DM",
      !dec("livre", "bia", true) && !dec("livre", "Bia", false) &&
      !dec(null, "Bia", true));
    check("2.7.0 social silencio: resto avisa normal (canal livre e DM)",
      dec("livre", "Caio", false) && dec("livre", "Caio", true) &&
      dec(null, "Caio", true));
    const cheio = {
      muted_channels: Array.from({ length: NOTIFY_MAX_CHANNELS },
        (_, i) => "c" + String(i).padStart(3, "0")),
      mentions_only_channels: ["avisos"],
      muted_users: Array.from({ length: NOTIFY_MAX_USERS },
        (_, i) => "user" + String(i).padStart(3, "0")),
    };
    const recusado = withChannelNotifyMode(cheio, "avisos", "muted");
    check("2.7.0 social silencio: no teto nao expulsa outro canal nem perde modo",
      channelNotifyMode(recusado, "avisos") === "mentions" &&
      recusado.muted_channels.length === NOTIFY_MAX_CHANNELS &&
      recusado.muted_channels.includes("c099"));
    const recusadoUser = withToggledMutedUser(cheio, "NovaPessoa", "Rafa");
    check("2.7.0 social silencio: no teto nao expulsa outra pessoa",
      !isUserMuted(recusadoUser, "NovaPessoa") &&
      recusadoUser.muted_users.length === NOTIFY_MAX_USERS);
    check("2.7.0 social silencio: motivo da decisao e explicito",
      notifyDecision({ prefs, channelId: "geral", author: "Caio",
        direct: true }).reason === "channel-muted" &&
      notifyDecision({ prefs, channelId: null, author: "Bia",
        direct: true }).reason === "user-muted" &&
      notifyDecision({ prefs, channelId: "avisos", author: "Caio",
        direct: false }).reason === "mentions-only");
  }

  // 29) offline visiveis, lista de DMs, fechar conversa, apelido
  {
    const known = [
      { name: "Bia", last_seen_at: 100 },
      { name: "bia", last_seen_at: 300 },
      { name: "Caio", last_seen_at: 200 },
      { name: "Rafa", last_seen_at: 999 },
      { name: "Duda", last_seen_at: 50 },
      { name: "", last_seen_at: 10 },
      "lixo",
    ];
    const off = offlineMembers(known, ["Caio", "Rafa"], "Rafa");
    check("2.7.0 social offline: sem online, sem eu, sem duplicar, recentes 1o",
      off.map((m) => m.name).join() === "bia,Duda" &&
      off[0].last_seen_at === 300);
    check("2.7.0 social offline: quem entra some da secao (vira online)",
      offlineMembers(known, ["Caio", "Rafa", "Bia"], "Rafa")
        .map((m) => m.name).join() === "Duda");
    check("2.7.0 social offline: normalize dedup fica com visto maior",
      normalizeKnownMembers(known)[0].name === "Rafa" &&
      normalizeKnownMembers(null).length === 0);
  }
  {
    const now = 1700000000000;
    check("2.7.0 social tempo: relativo agora/min/h/ontem/dias/data",
      relativeTimeLabel(now - 30000, now) === "agora" &&
      relativeTimeLabel(now - 5 * 60000, now) === "há 5 min" &&
      relativeTimeLabel(now - 3 * 3600000, now) === "há 3h" &&
      relativeTimeLabel(now - 26 * 3600000, now) === "ontem" &&
      relativeTimeLabel(now - 3 * 86400000, now) === "há 3 dias" &&
      relativeTimeLabel(0, now) === "");
    check("2.7.0 social tempo: visto por ultimo com gramatica",
      lastSeenLabel(now - 30000, now) === "visto por último agora" &&
      lastSeenLabel(now - 5 * 60000, now) === "visto por último há 5 min" &&
      lastSeenLabel(now - 26 * 3600000, now) === "visto por último ontem" &&
      lastSeenLabel(0, now) === "" &&
      /^visto por último em \d{2}\/\d{2}/.test(
        lastSeenLabel(now - 40 * 86400000, now)));
  }
  {
    const summaries = [
      { nick: "Bia", last_content: "oi do servidor", last_timestamp: 100,
        last_from: "Bia" },
      { nick: "Caio", last_content: "fala", last_timestamp: 300,
        last_from: "Rafa" },
      { nick: "Rafa", last_content: "eu mesmo", last_timestamp: 999,
        last_from: "Rafa" },
    ];
    const loaded = {
      Bia: [{ from: "Rafa", to: "Bia", content: "resposta nova",
              timestamp: 400 }],
      Duda: [{ from: "Duda", to: "Rafa", content: "",
               attachment: { name: "print.png" }, timestamp: 200 }],
      Vazia: [],
    };
    const rows = mergeDmSummaries(summaries, loaded, "Rafa");
    check("2.7.0 social dm lista: funde resumo+carregadas, recente 1o, sem eu",
      rows.map((r) => r.nick).join() === "Bia,Caio,Duda,Vazia" &&
      rows[0].last_content === "resposta nova" &&
      rows[0].last_from === "Rafa");
    check("2.7.0 social dm lista: carregada velha nao volta no tempo",
      mergeDmSummaries(summaries,
        { Caio: [{ from: "Caio", content: "velha", timestamp: 10 }] },
        "Rafa").find((r) => r.nick === "Caio").last_content === "fala");
    check("2.7.0 social dm lista: empate vale a carregada (edicao/apagada)",
      mergeDmSummaries(summaries,
        { Caio: [{ from: "Rafa", content: "editada", timestamp: 300 }] },
        "Rafa").find((r) => r.nick === "Caio").last_content === "editada");
    check("2.7.0 social dm previa: voce, anexo, vazia, quebra de linha",
      dmPreviewLabel(rows[0], "Rafa") === "Você: resposta nova" &&
      dmPreviewLabel(rows[2], "Rafa") === "[anexo: print.png]" &&
      dmPreviewLabel(rows[3], "Rafa") === "Sem mensagens ainda" &&
      dmPreviewLabel({ last_content: "linha1\nlinha2  fim",
        last_from: "Bia" }, "Rafa") === "linha1 linha2 fim");
    check("2.7.0 social dm resumo: da lista carregada e normalize dedup",
      dmSummaryFromMessages("Bia", []).last_timestamp === 0 &&
      normalizeDmSummaries([
        { nick: "Bia", last_timestamp: 1 }, { nick: "bia", last_timestamp: 2 },
      ]).length === 1);
  }
  {
    let map = withClosedDm({}, "Rafa", "Bia", true);
    check("2.7.0 social dm fechar: fecha so p/ meu apelido neste aparelho",
      closedDmsFor(map, "rafa").join() === "bia" &&
      closedDmsFor(map, "Outro").length === 0);
    map = withClosedDm(map, "Rafa", "BIA", false);
    check("2.7.0 social dm fechar: reabrir tira da lista (mensagem nova/abrir)",
      closedDmsFor(map, "Rafa").length === 0 &&
      Object.keys(map).length === 0);
    check("2.7.0 social dm fechar: nao fecha conversa consigo mesmo",
      Object.keys(withClosedDm({}, "Rafa", "rafa", true)).length === 0);
    check("2.7.0 social dm fechar: normalize lixo e teto por dono",
      Object.keys(normalizeClosedDms("lixo")).length === 0 &&
      normalizeClosedDms({ rafa: Array.from({ length: 250 },
        (_, i) => "user" + i) }).rafa.length === 200);
  }
  {
    const aviso = nickChangeWarning("Rafa", "RafaNovo");
    check("2.7.0 social apelido: aviso lista o que fica no apelido velho",
      aviso.includes('"Rafa"') && aviso.includes('"RafaNovo"') &&
      aviso.includes("perfil") && aviso.includes("cargo") &&
      aviso.includes("DMs") && aviso.includes("código pessoal") &&
      aviso.includes("silêncios") && aviso.includes("pessoa nova"));
    check("2.7.0 social apelido: sem troca ou so caixa nao avisa",
      nickChangeWarning("Rafa", "Rafa") === "" &&
      nickChangeWarning("Rafa", "rafa") === "" &&
      nickChangeWarning("", "Novo") === "" &&
      nickChangeWarning("Rafa", "  ") === "");
  }
  check("cliente 2.7.0 social: protocolo de silencio sem loop",
    ['"set_notify_prefs"', 'case "notify_prefs":',
     "applyNotifyPrefsFromServer(msg.notify_prefs)",
     "normalizeNotifyPrefs(msg.notify_prefs, state.name)",
     "pendingNotifyPrefs", "changeNotifyPrefs("]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0 social: menus de canal/membro/perfil/DM/offline",
    ["Silenciar canal", "Só menções", "Avisar tudo",
     "Silenciar pessoa", "Dessilenciar", "openOfflineMemberMenu(",
     "openDmMenu(", "data-dm-close", "closeDmConversation(",
     "Offline —", "visto por último", "respondeu você"]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0 social: welcome offline/dms e fechadas locais",
    ["msg.known_members", "msg.dm_summaries", '"fst-closed-dms-v1"',
     "mergeDmSummaries(state.dmSummaries, state.dms, state.name)",
     "isDmClosed(other)", "refreshDmSummaryFromList(other)"]
      .every((n) => app270.includes(n)));
  check("cliente 2.7.0 social: aviso de apelido nos dois caminhos",
    ["nickChangeWarning(state.name, nickTyped)",
     "nickChangeWarning(settings.nick, nick)"]
      .every((n) => app270.includes(n)) &&
    html270.includes("começa como pessoa nova") &&
    html270.includes("responderem uma mensagem minha"));
  check("css 2.7.0 social: esmaecido, previa DM, offline, resposta",
    [".badge-muted", ".dm-preview", ".dm-row-btn", ".member.offline",
     ".notify-indicator", ".msg.replied-to-me", ".mention-kind"]
      .every((n) => css270.includes(n)));
}


// ---------- 2.8.0 pacote 3: YouTube, @todos/@cargo, ducking,
// sala cheia/bitrate, convites, permissões, diagnóstico ----------
{
  const app280 = app;
  const html280 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  const css280 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8");

  // 37 YouTube
  check("2.8.0 yt parar: fila ou video alheio confirma; proprio sem fila nao",
    ytStopNeedsConfirm({ added_by: "Rafael" }, [], "Rafael") === false &&
    ytStopNeedsConfirm({ added_by: "Rafael" }, [{ video_id: "x" }], "Rafael") === true &&
    ytStopNeedsConfirm({ added_by: "Zé" }, [], "Rafael") === true &&
    ytStopNeedsConfirm(null, [], "Rafael") === false);
  check("2.8.0 yt rotulo: titulo quando ha, video_id quando nao",
    ytItemLabel({ title: "Lo-fi beats", video_id: "abc" }) === "Lo-fi beats" &&
    ytItemLabel({ title: "", video_id: "abc" }) === "abc" &&
    ytItemLabel({ title: "  ", video_id: "abc" }) === "abc" &&
    ytItemLabel(null) === "");
  check("2.8.0 yt erro: 100/101/150 pula, resto nao",
    ytErrorShouldSkip(100) && ytErrorShouldSkip(101) && ytErrorShouldSkip(150) &&
    !ytErrorShouldSkip(2) && !ytErrorShouldSkip(5) && !ytErrorShouldSkip(0));

  // 48 @todos/@cargo
  const roles280 = [
    { id: "r1", name: "Mod Chefe" },
    { id: "r2", name: "Membro" },
    { id: "r3", name: "Ação" },
  ];
  check("2.8.0 massa: @todos/@everyone/@here detecta, texto comum nao",
    detectMassMentionsClient("oi @todos", roles280).everyone === true &&
    detectMassMentionsClient("@everyone vem", roles280).everyone === true &&
    detectMassMentionsClient("@here vem", roles280).everyone === true &&
    detectMassMentionsClient("oi pessoal", roles280).everyone === false);
  check("2.8.0 massa: cargo com espaco casa sem espacos, prefixo nao",
    JSON.stringify(detectMassMentionsClient("@ModChefe ajuda", roles280).roleIds) === '["r1"]' &&
    detectMassMentionsClient("@Mod ajuda", roles280).roleIds.length === 0 &&
    roleMentionToken("Mod Chefe") === "ModChefe");
  check("2.8.0 massa: sem caixa/acento e e-mail colado nao chama",
    detectMassMentionsClient("@MEMBRO oi", roles280).roleIds.includes("r2") &&
    detectMassMentionsClient("@acao oi", roles280).roleIds.includes("r3") &&
    detectMassMentionsClient("manda p/ ze@todos.com", roles280).everyone === false &&
    detectMassMentionsClient("x@Membro", roles280).roleIds.length === 0);
  check("2.8.0 massa: texto de confirmacao claro",
    massMentionConfirmText({ everyone: true, roleNames: [] }).includes("todo mundo") &&
    massMentionConfirmText({ everyone: false, roleNames: ["Membro"] }).includes("o cargo Membro") &&
    massMentionConfirmText({ everyone: false, roleNames: [] }) === "");
  check("2.8.0 massa edicao: so confirma se massa e nova",
    massMentionIsNewClient(true, ["r2"], { everyone: true, roleIds: ["r2"] }) === false &&
    massMentionIsNewClient(false, [], { everyone: true, roleIds: [] }) === true &&
    massMentionIsNewClient(true, [], { everyone: true, roleIds: ["r2"] }) === true &&
    massMentionIsNewClient(false, [], { everyone: false, roleIds: [] }) === false);
  check("2.8.0 chamada: everyone/role, autor nao se chama, cargo so quem tem",
    messageCallKind({ author: "Zé", content: "@todos", mention_everyone: true },
      "Rafael", "u1", "r2") === "everyone" &&
    messageCallKind({ author: "Zé", content: "@Membro", mention_role_ids: ["r2"] },
      "Rafael", "u1", "r2") === "role" &&
    messageCallKind({ author: "Zé", content: "@Membro", mention_role_ids: ["r2"] },
      "Rafael", "u1", "r1") === null &&
    messageCallKind({ author: "Rafael", content: "@todos", mention_everyone: true },
      "Rafael", "u1", "r2") === null &&
    messageCallKind({ author: "Zé", content: "@todos @Rafael", mention_everyone: true },
      "Rafael", "u1", "r2") === "mention");

  // 49 ducking + volume da transmissao
  check("2.8.0 ducking: falando abaixa, silencio volta apos 0,5s",
    duckingTargetFactor({ enabled: true, intensityPct: 50, someoneSpeaking: true, lastSpokeAt: 0, now: 10000 }) === 0.5 &&
    duckingTargetFactor({ enabled: true, intensityPct: 50, someoneSpeaking: false, lastSpokeAt: 9800, now: 10000 }) === 0.5 &&
    duckingTargetFactor({ enabled: true, intensityPct: 50, someoneSpeaking: false, lastSpokeAt: 9000, now: 10000 }) === 1);
  check("2.8.0 ducking: desligado/intensidade 0 nao abaixa, teto 90",
    duckingTargetFactor({ enabled: false, intensityPct: 50, someoneSpeaking: true, now: 0 }) === 1 &&
    duckingTargetFactor({ enabled: true, intensityPct: 0, someoneSpeaking: true, now: 0 }) === 1 &&
    Math.abs(duckingTargetFactor({ enabled: true, intensityPct: 200, someoneSpeaking: true, now: 0 }) - 0.1) < 1e-9);
  check("2.8.0 ducking: transicao suave sem salto e com snap",
    duckingStepFactor(1, 0.5) < 1 && duckingStepFactor(1, 0.5) > 0.5 &&
    duckingStepFactor(0.51, 0.5) === 0.5 &&
    duckingStepFactor(0.5, 1) > 0.5 && duckingStepFactor(0.5, 1) < 1);
  check("2.8.0 volume: ducking multiplica o manual sem mudar a base",
    Math.abs(peerVolumePlan(100, 200, { duckFactor: 0.5 }).effective - 1) < 1e-9 &&
    Math.abs(peerVolumePlan(100, 100, { duckFactor: 0.5 }).effective - 0.5) < 1e-9 &&
    peerVolumePlan(100, 100, {}).effective === 1);

  // 54 sala cheia/bitrate
  check("2.8.0 sala: ocupacao com/sem limite e cheia",
    voiceOccupancyLabel(3, 5) === "3/5" &&
    voiceOccupancyLabel(3, 0) === "3" &&
    voiceOccupancyLabel(0, 0) === "" &&
    voiceRoomIsFull(5, 5) === true && voiceRoomIsFull(4, 5) === false &&
    voiceRoomIsFull(9, 0) === false);
  check("2.8.0 bitrate: teto do canal, vale o menor",
    channelBitrateCapBps({ bitrate_kbps: 64 }) === 64000 &&
    channelBitrateCapBps({}) === 0 &&
    cappedBitrateBps(2500000, 64000) === 64000 &&
    cappedBitrateBps(32000, 64000) === 32000 &&
    cappedBitrateBps(2500000, 0) === 2500000);

  // 55 convites
  const now280 = 1000000;
  check("2.8.0 convite: estado ativo/expirado/revogado/esgotado",
    inviteStatus({ expires_at: 0, max_uses: 0, uses: 3 }, now280).key === "active" &&
    inviteStatus({ expires_at: now280 - 1 }, now280).key === "expired" &&
    inviteStatus({ revoked: true, expires_at: now280 - 1 }, now280).key === "revoked" &&
    inviteStatus({ max_uses: 1, uses: 1 }, now280).key === "exhausted");
  check("2.8.0 convite: rotulo de usos",
    inviteUsesLabel({ uses: 1, max_uses: 5 }) === "1/5 uso(s)" &&
    inviteUsesLabel({ uses: 2, max_uses: 0 }).includes("ilimitado"));

  // 56 permissoes por canal
  check("2.8.0 permissao: lista vazia todos, com cargos so quem tem, dono sempre",
    roleListAllowsClient([], null, false) === true &&
    roleListAllowsClient(["r2"], "r2", false) === true &&
    roleListAllowsClient(["r2"], "r1", false) === false &&
    roleListAllowsClient(["r2"], null, false) === false &&
    roleListAllowsClient(["r2"], null, true) === true);
  check("2.8.0 permissao: canal speak/attach/screen separados",
    channelPermAllows({ speak_role_ids: ["r2"] }, "speak", "r1", false) === false &&
    channelPermAllows({ speak_role_ids: ["r2"] }, "attach", "r1", false) === true &&
    channelPermAllows({ screen_role_ids: ["r2"] }, "screen", "r2", false) === true &&
    channelPermAllows(null, "speak", null, false) === true);
  check("2.8.0 speak_blocked cala igual mute do dono",
    isServerSilenced({ speak_blocked: true }) === true &&
    isServerSilenced({}) === false);

  // 86 diagnostico
  const diagReports = [
    { id: "cp", type: "candidate-pair", nominated: true, state: "succeeded",
      localCandidateId: "lc", remoteCandidateId: "rc", currentRoundTripTime: 0.08 },
    { id: "lc", type: "local-candidate", candidateType: "relay", protocol: "udp" },
    { id: "rc", type: "remote-candidate", candidateType: "srflx", protocol: "udp" },
    { id: "ca", type: "codec", mimeType: "audio/opus" },
    { id: "cv", type: "codec", mimeType: "video/VP8" },
    { id: "ia", type: "inbound-rtp", kind: "audio", codecId: "ca",
      packetsReceived: 900, packetsLost: 100, jitter: 0.012 },
    { id: "iv", type: "inbound-rtp", kind: "video", codecId: "cv",
      packetsReceived: 500, packetsLost: 0, jitter: 0.004 },
  ];
  const diagSum = summarizePeerDiag(diagReports);
  check("2.8.0 diagnostico: relay, codecs, perda, jitter, RTT",
    diagSum.relay === true &&
    diagSum.localCandidateType === "relay" &&
    diagSum.audioCodec === "audio/opus" &&
    diagSum.videoCodec === "video/VP8" &&
    Math.abs(diagSum.lossPct - 100 / 15) < 0.01 &&
    Math.abs(diagSum.jitterMs - 12) < 0.01 &&
    Math.abs(diagSum.rttMs - 80) < 0.01);
  check("2.8.0 diagnostico: sem peer/relatorio vazio nao quebra",
    summarizePeerDiag([]).candidatePair === null &&
    summarizePeerDiag(null).lossPct === null &&
    summarizePeerDiag([null, {}]).relay === false);
  check("2.8.0 diagnostico: motivo provavel em portugues",
    diagReason({ speakBlocked: true }).includes("sem permissão de falar") &&
    diagReason({ muted: true }).includes("mutado") &&
    diagReason({ myVolumePct: 0, hasPeer: true }).includes("0%") &&
    diagReason({ hasPeer: false }).includes("mesma sala") &&
    diagReason({ hasPeer: true, relay: true, lossPct: 9 }).includes("relay") &&
    diagReason({ hasPeer: true, lossPct: 0, rttMs: 40 }).includes("tudo certo"));

  // fiação no cliente (strings)
  check("cliente 2.8.0 yt: confirma parar, pula embed, titulo na fila",
    ["ytStopNeedsConfirm(yt.server && yt.server.current,",
     "scheduleYtEmbedSkip()", "ytErrorShouldSkip(e.data)",
     "ytItemLabel(item)", "item_id"]
      .every((n) => app280.includes(n)));
  check("cliente 2.8.0 massa: confirma antes, recusa do servidor, autocomplete",
    ["confirmMassMentionIfNeeded(", "confirm_mass_mention: true",
     'msg.code === "mass_mention_confirm"', "handleMassMentionRefusal(msg)",
     '"@todos"', "detectMassMentionsClient("]
      .every((n) => app280.includes(n)));
  check("cliente 2.8.0 ducking/volume tela: slider, config, padrao ligado suave",
    ["tile-menu", "screenVolumes", "duckingEnabled: true",
     "duckingIntensity: 50", "setScreenVolume(", "updateDucking()"]
      .every((n) => app280.includes(n)) &&
    html280.includes('id="set-ducking"') &&
    html280.includes('id="set-ducking-intensity"'));
  check("cliente 2.8.0 sala: ocupacao, cheia com rollback, teto bitrate",
    ["voiceOccupancyLabel(occupantCount, c.user_limit)",
     "pendingVoiceJoin", "Sala cheia:",
     "cappedBitrateBps(", "currentRoomBitrateCapBps()"]
      .every((n) => app280.includes(n)));
  check("cliente 2.8.0 convites: request_id, codigo uma vez, revogar, login",
    ['event: "invite_create"', "request_id: requestId",
     'case "invite_created":', 'case "invites_updated":',
     "data-invite-revoke", "inviteStatus(inv, now)"]
      .every((n) => app280.includes(n)) &&
    html280.includes('data-admin-tab="invites"') &&
    html280.includes("não aparece de novo") &&
    html280.includes("Senha do servidor ou código de convite") &&
    html280.includes("Convite só barra quem não tem se houver senha do servidor definida"));
  check("cliente 2.8.0 permissoes: editor canal, posicao cargo, botoes",
    ['ownerAction("set_channel_permissions", payload)',
     "data-chan-perm", "data-role-position", "admin-new-role-position",
     "updateAttachPermission()", "X-FST-Channel-Id", "voice.speakBlocked"]
      .every((n) => app280.includes(n)) &&
    html280.includes("Posição (hierarquia)"));
  check("cliente 2.8.0 diagnostico: modal, botao, atualizar, Esc",
    ["openVoiceDiag(u)", "renderVoiceDiag", "summarizePeerDiag(reports)",
     "diagReason(d)", "tile-menu", "closeVoiceDiag"]
      .every((n) => app280.includes(n)) &&
    html280.includes('id="diag-modal"') &&
    html280.includes('id="diag-refresh"'));
  check("css 2.8.0: sala cheia, convite, permissoes, diagnostico",
    [".voice-limit-tag.full", ".invite-code-box", ".chan-perm-editor",
     ".diag-reason", ".ctx-slider"]
      .every((n) => css280.includes(n)));
}

// --- visual 2.9.0 (pacote 4) ---
{
  const darkBlue = readableNameColor("#1d3fae", false);
  check("2.9.0 cor nome: azul escuro clareia no tema escuro",
    /hsl\(\d+ \d+% (6[8-9]|[7-9]\d|100)%\)/.test(darkBlue), darkBlue);
  const lightYellow = readableNameColor("#f5c86b", true);
  check("2.9.0 cor nome: amarelo claro escurece no tema claro",
    /hsl\(\d+ \d+% ([0-2]\d|3[0-8])%\)/.test(lightYellow), lightYellow);
  check("2.9.0 cor nome: inválida vira neutro seguro (2.24.0 item 36)",
    readableNameColor("banana", false) === "hsl(0 0% 78%)" &&
    readableNameColor("red;position:fixed", true) === "hsl(0 0% 32%)");
  const base = { author_id: "u1", author: "Rafael", timestamp: 1700000000000 };
  check("2.9.0 agrupar: mesmo autor em 1 min agrupa",
    shouldGroupMessage(base, { ...base, timestamp: base.timestamp + 60000 }));
  check("2.9.0 agrupar: outro autor não agrupa",
    !shouldGroupMessage(base, { ...base, author_id: "u2", timestamp: base.timestamp + 60000 }));
  check("2.9.0 agrupar: resposta não agrupa",
    !shouldGroupMessage(base, { ...base, reply_to: { id: "x" }, timestamp: base.timestamp + 60000 }));
  check("2.9.0 agrupar: 10 min depois não agrupa",
    !shouldGroupMessage(base, { ...base, timestamp: base.timestamp + 600000 }));
  check("2.9.0 agrupar: sistema não agrupa",
    !shouldGroupMessage({ ...base, system: true }, { ...base, timestamp: base.timestamp + 1000 }));
  check("2.9.0 jumbo: só emoji é jumbo", isJumboEmoji("😂😂"));
  check("2.9.0 jumbo: emoji com texto não é", !isJumboEmoji("😂 kkk"));
  check("2.9.0 jumbo: texto comum não é", !isJumboEmoji("boa noite"));
  const fs290 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8");
  const html290 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  const app290 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
  check("2.9.0 css: reset, foco, scrollbar, gaveta, interruptor, miniatura",
    ["box-sizing: border-box", ":focus-visible", "scrollbar-width: thin",
     "body.drawer-open #sidebar", 'input[type="checkbox"]:checked',
     ".theme-mini", ".date-divider", ".msg.grouped", ".msg-content.jumbo",
     "#stage-controls .vc-btn.big", "[data-tip]::after"]
      .every((n) => fs290.includes(n)));
  check("2.9.0 html: gaveta, rótulos login, fechar configurações, ícones",
    ['id="btn-drawer"', 'id="drawer-veil"', 'for="nick-input"',
     'id="settings-close-x"', 'id="settings-applied"', 'data-tip="Menções"',
     'id="my-status-dot"'].every((n) => html290.includes(n)) &&
    !html290.includes("👑 Admin") && !html290.includes("▶ YouTube juntos"));
  check("2.9.0 cliente: agrupamento, divisores, aplica na hora, yt vermelho",
    ["shouldGroupMessage(prev, m)", "dateDividerHtml", "unreadDividerHtml",
     "saveAndApplySettings({ instant: true, fromId: id })", "yt-playing",
     "theme-mini", 'icon("crown"'].every((n) => app290.includes(n)));
}


// --- correção 2.9.1: configurações opacas (prints do Rafael) ---
{
  const css291 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const html291 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8");
  check("2.9.1 css: configurações/admin/popovers opacos (modal-bg)",
    ["#settings-modal { background: var(--modal-bg); }",
     ".settings-layout, .settings-content { background: var(--modal-bg); }",
     ".head-panel, .msg-actions",
     ".modal.admin-modal { background: var(--modal-bg); }"]
      .every((n) => css291.includes(n)));
  check("2.9.1 css: amostra de tema sem largura residual de 58px",
    css291.includes(".theme-option {\n  display: block; width: auto; min-width: 0;") &&
    css291.includes("grid-template-columns: repeat(3, minmax(0, 1fr));") &&
    css291.includes(".theme-check { position: static; }") &&
    css291.includes("max-width: none; margin-top: 0; text-align: left;"));
  check("2.9.1 html: sem faixa Fechar, salvar só em Meu perfil",
    !html291.includes('id="settings-close"') &&
    html291.indexOf('id="settings-save"') > html291.indexOf('id="set-nick"') &&
    html291.indexOf('id="settings-save"') < html291.indexOf("<h4>Tema</h4>") &&
    html291.indexOf('id="set-nick"') < html291.indexOf("<h4>Tema</h4>"));
  check("2.9.1 css: salvar com largura normal, conteúdo sem teto antigo",
    css291.includes("#settings-save {\n  width: auto;") &&
    css291.includes(".settings-content { max-height: none;"));
  const app291 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8");
  check("2.9.1 css: coluna de 760px e barra de rolagem sempre visível",
    css291.includes(".settings-pane { max-width: 760px; margin-inline: auto; }") &&
    css291.includes(".admin-pane { max-width: 760px; margin-inline: auto; }") &&
    css291.includes("overflow-y: scroll; /* barra sempre presente") &&
    css291.includes(".settings-pane, .admin-pane { max-width: none; }"));
  check("2.9.1 cliente: pílula de mais opções some no fim (config + admin)",
    ["function attachScrollHint(scroller, host)",
     "Mais opções abaixo",
     'host.classList.toggle("has-more", plan.visible)',
     "updateSettingsScrollHint = attachScrollHint(conteudo, layout)",
     'document.querySelector(".admin-content")',
     "host._scrollHintUpdate = queue"].every((n) => app291.includes(n)) &&
    css291.includes(".scroll-host.has-more .scroll-more-hint { opacity: 1;"));
  check("2.9.1 html: exemplos removidos de Bio/Atividade/Outros jogos",
    !html291.includes("jogo Rust e Lost Ark") &&
    !html291.includes('placeholder="Ex.: jogando Rust"') &&
    !html291.includes("VALORANT-Win64-Shipping"));
}

// --- correção 2.9.3: soundboard acima dos controles (print do Rafael) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const css293 = norm("web/style.css");
  const app293 = norm("web/app.js");
  const html293 = norm("web/index.html");
  check("2.9.3 css: soundboard flutua acima da barra de controles, opaco",
    css293.includes("bottom: calc(var(--stage-controls-h) + 14px);") &&
    css293.includes("width: min(680px, calc(100% - 28px));") &&
    css293.includes("overflow-y: auto; z-index: 35; margin: 0;") &&
    css293.includes("#soundboard-panel {\n  position: absolute; left: 50%; transform: translateX(-50%);"));
  check("2.9.3 css: rodapé do palco reservado (quadros/placeholder/player clicáveis)",
    css293.includes("#stage-wrap:has(> #stage-controls:not(.hidden)) #stage-body {\n  padding-bottom: var(--stage-controls-h);\n}") &&
    css293.includes("#stage-controls > * { pointer-events: auto; }") &&
    css293.includes("#stage-wrap:has(> #soundboard-panel:not(.hidden)) #stage-controls"));
  check("2.9.3 css: irmãos acima dos controles (fixadas/busca/menções, emoji, contexto)",
    css293.includes(".head-panel {\n  position: absolute; top: calc(100% + 6px); right: 14px; z-index: 60;") &&
    css293.includes("#emoji-panel {\n  position: fixed; z-index: 90;") &&
    css293.includes("#context-menu {\n  position: fixed; z-index: 95;"));
  check("2.9.3 css: celular com painel largo e alvos maiores",
    css293.includes("#soundboard-grid { grid-template-columns: repeat(auto-fit, minmax(96px, 1fr)); }") &&
    css293.includes("#soundboard-grid button { min-height: 52px; }"));
  check("2.9.3 cliente: mede a barra, aria-expanded, clique fora e sair da voz fecha",
    ["function setSoundboardOpen(open)",
     "const h = 0; // 2.40.10: sem barra de controles embaixo do palco",
     'setProperty("--stage-controls-h", h + "px")',
     'if (!e.target.closest("#soundboard-panel, #vc-soundboard"))',
     '$("vc-soundboard").setAttribute("aria-expanded", "false");']
      .every((n) => app293.includes(n)) &&
    html293.includes('id="vc-soundboard" aria-expanded="false" aria-controls="soundboard-panel"'));
}

// --- pacote 1 seguranca 2.9.3 (itens 30,31,32,35,42,44,45,47,48,56) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const main293 = norm("src/main.rs");
  const app293s = norm("web/app.js");
  const linkBat = norm("INICIAR-COM-LINK.bat");
  const iniciarBat = norm("INICIAR.bat");
  const publicarBat = norm("PUBLICAR-ATUALIZACAO.bat");
  const gitignore = norm(".gitignore");
  check("2.9.3 seguranca: origin/host, bind loopback, push hostname",
    ["fn origin_allowed(", "fn bind_ip(", "fn parse_https_url(",
     "request_origin_ok(&headers)", "FST_ALLOWED_HOSTS", "FST_LAN"]
      .every((n) => main293.includes(n)) &&
    linkBat.includes('set "FST_BIND=127.0.0.1"') &&
    iniciarBat.includes('set "FST_LAN=1"'));
  check("2.9.3 seguranca: commit so do link e gitignore de dados",
    linkBat.includes("PUBLICAR-LINK.ps1") &&
    gitignore.includes("data.json.*") &&
    gitignore.includes("*.corrompido-*") &&
    gitignore.includes("*.tmp") &&
    publicarBat.includes("validar-updater"));
  check("2.9.3 seguranca: upload autentica antes do corpo, limite apelido+IP",
    ["read_body_after_auth", "upload_rate_key(name, ip)",
     "body: Body"].every((n) => main293.includes(n)) &&
    !main293.includes("log.entry(user_id.clone())"));
  check("2.9.3 seguranca: dono protegido, digitando, convite, 1o codigo",
    ["is_known_owner_name", "can_set_first_pin", "allow_pin",
     "invite_revoked", "pin_first_needs_owner"]
      .every((n) => main293.includes(n)) &&
    app293s.includes('data-admin-act="allow_pin"'));
  check("2.9.3 seguranca: Argon2id com migracao do hash antigo",
    main293.includes("Argon2id") &&
    main293.includes("pin_hash_needs_upgrade") &&
    main293.includes("upgrade_panel_credential") &&
    norm("Cargo.toml").includes('argon2 = "0.5"'));
}

// --- pacote 2 celular 2.10.0 (itens 1,2,3,4,8,11 da previa aprovada) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const css210 = norm("web/style.css");
  const app210 = norm("web/app.js");
  const html210 = norm("web/index.html");

  // item 2: palco/chat alternados no celular, lado a lado no desktop
  check("2.10.0 palco/chat: celular alterna, desktop convive, sem palco e chat",
    mobileStageChatView(360, true, false) === "stage" &&
    mobileStageChatView(360, true, true) === "chat" &&
    mobileStageChatView(760, true, false) === "stage" &&
    mobileStageChatView(761, true, false) === "stage" &&
    mobileStageChatView(900, true, true) === "chat" &&
    mobileStageChatView(901, true, false) === "both" &&
    mobileStageChatView(1440, true, true) === "both" &&
    mobileStageChatView(360, false, false) === "chat");
  check("2.10.0 palco/chat: abas com selo que limpa ao abrir, sem desmontar palco",
    html210.includes('id="mobile-stage-chat-seg"') &&
    html210.includes('id="seg-palco"') && html210.includes('id="seg-chat-badge"') &&
    app210.includes('function setMobileStageChat(view)') &&
    app210.includes("layout.chatUnread = 0; // selo da aba Chat limpa ao abrir") &&
    css210.includes("body.mobile-chat-view #stage-wrap {\n    position: absolute; top: 0; right: 0; bottom: 0; left: 0; inset: 0; visibility: hidden;") &&
    css210.includes("#mobile-stage-chat-seg button.on { background: var(--accent);"));
  check("2.10.0 palco/chat: DM no palco acende selo, abrir chat marca lida",
    app210.includes("// palco na frente (celular/desktop): selo na aba Chat") &&
    app210.includes("if (state.dmCurrent) markDmRead(state.dmCurrent);"));

  // item 1: gaveta nao cobre modais/menus
  check("2.10.0 gaveta: toda sobreposicao fecha a gaveta",
    ["modal", "menu", "emoji", "lightbox", "head-panel", "sheet", "call", "rules"]
      .every((k) => drawerClosesForOverlay(k)) &&
    !drawerClosesForOverlay("drawer") && !drawerClosesForOverlay(""));
  check("2.10.0 gaveta: z-index modal/menu acima da gaveta (120)",
    css210.includes(".modal-backdrop { z-index: 140; }") &&
    css210.includes("#admin-modal { z-index: 150; }") &&
    css210.includes("#context-menu { z-index: 160; }") &&
    css210.includes("#emoji-panel { z-index: 165; }") &&
    css210.includes("#call-modal { z-index: 170; }") &&
    css210.includes(".head-panel { z-index: 125; }"));
  check("2.10.0 gaveta: engrenagem, menus de canal/DM, perfil, admin fecham",
    app210.includes('closeDrawerForOverlay("modal"); // engrenagem dentro da gaveta') &&
    app210.includes('closeDrawerForOverlay("menu"); // menu de canal/DM/membro por cima') &&
    (app210.match(/closeDrawerForOverlay\(/g) || []).length >= 12 &&
    app210.includes("function openDrawer() {"));

  // item 3: YouTube com campo/fila em tela pequena
  check("2.10.0 youtube: texto vazio acompanha a posicao do campo",
    ytEmptyHint(360).includes("abaixo") && ytEmptyHint(900).includes("abaixo") &&
    ytEmptyHint(901).includes("ao lado") && ytEmptyHint(1440).includes("ao lado") &&
    html210.includes('id="yt-empty-hint"') &&
    !html210.includes("Cole um link do YouTube ao lado e aperte"));
  check("2.10.0 youtube: <=900px campo/botoes/fila visiveis, mesmo focado",
    css210.includes("@media (max-width: 900px) {\n  #yt-body { flex-direction: column;") &&
    css210.includes("#stage-body.focus-yt #yt-side,\n  #stage-body.focus-tile #yt-side { display: block; }") &&
    css210.includes("#yt-add {\n    position: sticky;") &&
    css210.includes(".yt-add-btns button { min-height: 44px; }") &&
    html210.includes('id="yt-play-now">Tocar agora') &&
    html210.includes('id="yt-enqueue">+ Fila') &&
    html210.includes('inputmode="url"'));

  // item 4: cabecalho 360px
  check("2.10.0 cabecalho: botoes cabem em 320/360/390 sem cortar",
    css210.includes("#channel-title {\n  min-width: 0;") &&
    css210.includes("text-overflow: ellipsis;") &&
    css210.includes("@media (max-width: 380px) {\n  .head-btn { width: 34px;") &&
    css210.includes("@media (max-width: 340px) {\n  .head-btn { width: 32px;"));
  check("2.10.0 cabecalho: busca vira lupa e expande, bolinha de conexao fica",
    html210.includes('id="btn-search-mobile"') &&
    html210.includes('id="btn-search-back"') &&
    app210.includes("function setMobileSearchOpen(open)") &&
    css210.includes("body.mobile-search-open #search-input, body.search-open #search-input {") &&
    css210.includes("#conn-status { display: inline-flex; font-size: 0;") || css210.includes("#conn-status { display: inline-flex !important;") &&
    app210.includes('el.setAttribute("aria-label", "Conexão: " + label);') &&
    html210.includes('id="btn-mentions"') && html210.includes('id="btn-pins"'));

  // item 8: acoes no toque
  check("2.10.0 folha: ordem da previa e permissoes (minha/moderacao/sem texto)",
    messageSheetActions({ mine: true, canDelete: true, canPin: true, isPinned: false, hasContent: true })
      .join(",") === "reply,pin,copy,edit,delete" &&
    messageSheetActions({ mine: false, canDelete: false, canPin: true, isPinned: true, hasContent: false })
      .join(",") === "reply,unpin" &&
    messageSheetActions({ mine: false, canDelete: true, canPin: false, hasContent: true })
      .join(",") === "reply,copy,delete");
  check("2.10.0 folha: dots unico, segurar, alvos >=40px, hover desktop intacto",
    html210.includes('id="msg-sheet-wrap"') &&
    app210.includes("function openMsgSheet(m, ctx)") &&
    app210.includes('data-msg-dots tabindex="-1" aria-label="Ações da mensagem"') &&
    app210.includes('if (e.pointerType === "mouse") return; // desktop: hover de sempre') &&
    css210.includes(".msg-actions { display: none !important; }") &&
    css210.includes(".msg-dots { display: inline-flex; opacity: .75; }") &&
    css210.includes("width: 40px; height: 40px;") &&
    css210.includes("min-height: 52px;") &&
    css210.includes(".msg:hover .msg-actions, .msg:focus-within .msg-actions") &&
    app210.includes("async function copyMessageText(text)"));

  // item 11: configuracoes lista -> pagina
  check("2.10.0 configuracoes: lista/pagina no celular, desktop como sempre",
    settingsMobileView(360, false) === "list" &&
    settingsMobileView(360, true) === "page" &&
    settingsMobileView(761, true) === "desktop" &&
    settingsMobileView(1440, false) === "desktop");
  check("2.10.0 configuracoes: lista tela cheia, voltar, perfil no topo, opaco",
    html210.includes('id="settings-back"') &&
    html210.includes('id="settings-title"') &&
    app210.includes("function settingsMobileBack()") &&
    app210.includes("resetSettingsMobilePage(); // celular: abre na lista") &&
    app210.includes('perfilMobile.id = "settings-mobile-profile";') &&
    css210.includes("#settings-modal.settings-mobile-list .settings-content { display: none; }") &&
    css210.includes("#settings-modal.settings-mobile-page .settings-nav { display: none; }") &&
    css210.includes("min-height: 56px; padding: 10px 16px;") &&
    css210.includes("#settings-modal { background: var(--modal-bg); }") &&
    css210.includes(".settings-pane { max-width: 760px; margin-inline: auto; }"));
  check("2.10.0 configuracoes: todas as abas na lista com icone e resumo",
    ["Meu perfil", "Aparência", "Voz e vídeo", "Sons", "Soundboard",
     "Atalhos", "Dono do servidor", "Outros", "Sobre"]
      .every((n) => app210.includes('"' + n + '"')) &&
    app210.includes("settings-nav-sub") &&
    app210.includes("saveAndApplySettings({ instant: true, fromId: id })"));
  check("2.10.0 admin celular: abas rolaveis com alvo de 44px",
    css210.includes(".admin-nav-item { white-space: nowrap; min-height: 44px; }") &&
    html210.includes('data-admin-tab="overview"'));
  check("2.10.0 paisagem e membros sobrepostos sem esmagar",
    css210.includes("@media (max-width: 760px) and (max-height: 500px)") &&
    css210.includes("body.members-mobile-open #member-list {") &&
    app210.includes("layout.membersMobileOpen = !layout.membersMobileOpen;"));
}


// --- travamentos pacote 3 frente A (36/38/39/40/59/60/74) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const appA = norm("web/app.js");

  // item 36: banido/revogado/expulso/castigado
  check("36 eviction: ban/kick/disconnect sai da voz e limpa quero-voltar",
    ["ban", "kick", "disconnect", "disconnect_voice"].every((a) => {
      const p = voiceEvictionPlan(a);
      return p.leaveVoice && p.clearWant && p.stopCapture;
    }));
  check("36 eviction: castigo para captura mas fica ouvindo na sala",
    (() => { const p = voiceEvictionPlan("timeout");
      return !p.leaveVoice && !p.clearWant && p.stopCapture; })() &&
    !voiceEvictionPlan("server_mute").stopCapture &&
    !voiceEvictionPlan("move").leaveVoice &&
    !voiceEvictionPlan("").leaveVoice);
  check("36 recusa: banido/expulso e erro pre-login limpam desejo de voz",
    entryRefusalPlan({ authed: true, message: "Você foi banido do servidor" }).clearWant &&
    entryRefusalPlan({ authed: true, message: "você foi expulso" }).leaveVoice &&
    entryRefusalPlan({ authed: false, message: "Senha errada" }).refused &&
    !entryRefusalPlan({ authed: true, message: "Sala cheia" }).refused);
  check("36 presenca: servidor sem minha sala = sair; outra sala = adotar; join pendente nao reconcilia",
    presenceVoiceReconcile({ authed: true, localChannel: "voz1", serverChannel: null }) === "leave" &&
    presenceVoiceReconcile({ authed: true, localChannel: "voz1", serverChannel: "voz2" }) === "adopt" &&
    presenceVoiceReconcile({ authed: true, localChannel: "voz1", serverChannel: "voz1" }) === "none" &&
    presenceVoiceReconcile({ authed: true, localChannel: "voz1", serverChannel: null, pendingChannel: "voz1" }) === "none" &&
    presenceVoiceReconcile({ authed: true, localChannel: "voz1", serverChannel: null, joining: true }) === "none" &&
    presenceVoiceReconcile({ authed: false, localChannel: "voz1", serverChannel: null }) === "none" &&
    presenceVoiceReconcile({ authed: true, localChannel: null, serverChannel: "voz1" }) === "none");
  check("36 cliente: revogado/recusado sai antes de fechar socket, onclose nao grava voltar bloqueado",
    appA.includes("state.wantVoiceChannel = null;\n      if (voice.channelId || voice.joinPendingGen !== null) leaveVoice(false);") &&
    appA.includes("if (voice.channelId && !state.entryBlocked)") &&
    appA.includes("const eviction = voiceEvictionPlan(msg.action);") &&
    appA.includes("presenceVoiceReconcile({") &&
    appA.includes("stopPreviewLoop(); // sem conexão não captura prévia (36/60)"));
  check("36 cliente: castigo para camera/tela/previa e barra religar",
    appA.includes("// castigo começou (36): câmera/tela/prévia param na hora") &&
    appA.includes("a câmera volta quando o prazo acabar") &&
    appA.includes("a tela volta quando o prazo acabar"));

  // item 38: drop fora do chat
  check("38 drop: arquivo fora do chat bloqueia, dentro envia, texto/canal ignora",
    fileDropPlan(["Files"], false) === "block" &&
    fileDropPlan(["Files", "text/plain"], true) === "allow-chat" &&
    fileDropPlan(["text/plain"], false) === "ignore" &&
    fileDropPlan([], false) === "ignore" &&
    fileDropPlan(null, false) === "ignore");
  check("38 cliente: documento bloqueia dragover/drop de arquivo, chat mantem envio",
    appA.includes('document.addEventListener("dragover"') &&
    appA.includes('document.addEventListener("drop"') &&
    appA.includes('if (plan === "block") e.preventDefault();') &&
    appA.includes("if (e.dataTransfer) sendFiles(e.dataTransfer.files);") &&
    appA.includes('e.dataTransfer.dropEffect = plan === "allow-chat" ? "copy" : "none";'));

  // item 39: configuracoes sem pedir camera/mic ao abrir
  check("39 opcoes: sem permissao rotulo generico e escolha salva preservada",
    (() => {
      const opts = deviceOptionsPlan(
        [{ kind: "audioinput", deviceId: "a1", label: "" },
         { kind: "videoinput", deviceId: "v1", label: "Cam" }],
        "audioinput", "sumido", "Microfone padrão");
      return opts.length === 3 && opts[0].value === "" &&
        opts[1].label === "Microfone padrão 1" &&
        opts[2].value === "sumido" && opts[2].preserved === true;
    })() &&
    deviceOptionsPlan([{ kind: "audioinput", deviceId: "a1", label: "Mic" }],
      "audioinput", "a1", "Microfone padrão").length === 2 &&
    deviceOptionsPlan(null, "audioinput", "", "Microfone padrão").length === 1);
  check("39 permissao: so aba Voz e video; rotulo conhecido nao pede; negado nao insiste",
    settingsTabNeedsDevices("Voz e vídeo") &&
    !settingsTabNeedsDevices("Aparência") &&
    !settingsTabNeedsDevices("Meu perfil") &&
    deviceLabelsPlan({ labelsKnown: true }) === "enumerate" &&
    deviceLabelsPlan({ labelsKnown: false, denied: true }) === "skip" &&
    deviceLabelsPlan({ labelsKnown: false }) === "request");
  check("39 cliente: abrir mostra primeiro sem getUserMedia; aba/teste pedem",
    (() => {
      const open = appA.slice(appA.indexOf("async function openSettings()"),
        appA.indexOf("function updateSettingsModeRows()"));
      return !open.includes("getUserMedia") &&
        open.indexOf('$("settings-modal").classList.remove("hidden")') <
          open.indexOf("populateDevices().catch") &&
        appA.includes("if (settingsTabNeedsDevices(rotulo))") &&
        appA.includes("async function ensureDeviceLabels()");
    })());

  // itens 40/60: captura assincrona revalidada
  check("40/60 captura: geracao/sala/stream diferentes invalidam; iguais valem",
    asyncCaptureStillValid({ gen: 2, channelId: "v1", streamId: "s1" },
      { gen: 2, channelId: "v1", streamId: "s1", authed: true, enabled: true, trackLive: true }) &&
    !asyncCaptureStillValid({ gen: 2, channelId: "v1" },
      { gen: 3, channelId: "v1" }) &&
    !asyncCaptureStillValid({ gen: 2, channelId: "v1" },
      { gen: 2, channelId: null }) &&
    !asyncCaptureStillValid({ streamId: "s1" }, { streamId: null }) &&
    !asyncCaptureStillValid({ gen: 1 }, { gen: 1, authed: false }) &&
    !asyncCaptureStillValid({ gen: 1 }, { gen: 1, enabled: false }) &&
    !asyncCaptureStillValid({ gen: 1 }, { gen: 1, trackLive: false }) &&
    !asyncCaptureStillValid(null, { gen: 1 }));
  check("40 cliente: troca de mic com trava, orfa para, erro por peer isolado",
    appA.includes("const captured = { gen: ++voice.micSwitchGen, channelId: voice.channelId };") &&
    appA.includes("stream.getTracks().forEach((t) => t.stop()); // órfã: ninguém usa") &&
    appA.includes("voice.micSwitchGen++; // troca de mic em voo não ressuscita captura (40)") &&
    appA.includes("for (let sweep = 0; sweep < 2; sweep++)") &&
    appA.includes("peer.senders.mic = null; failures++;"));
  check("60 cliente: previa revalida geracao/estado antes de enviar e nao empilha",
    appA.includes("let previewInFlight = false;") &&
    appA.includes("if (!stillValid() || !previewAudience()) return;") &&
    appA.includes("voice.previewGen++; // captura de prévia em voo não envia mais (60)") &&
    appA.includes("stopPreviewLoop(); // prévia em voo é invalidada (60), mesmo sem tela"));

  // item 59: peer morto recriado com teto
  check("59 recuperacao: impolite reinicia, esgotado recria, polite espera e recria, teto desiste",
    peerRecoveryPlan({ polite: false, attempts: 0, recreations: 0, state: "failed" }).action === "restart" &&
    peerRecoveryPlan({ polite: false, attempts: ICE_RESTART_MAX_ATTEMPTS, recreations: 0, state: "failed" }).action === "recreate" &&
    peerRecoveryPlan({ polite: true, attempts: 0, recreations: 0, state: "disconnected" }).delayMs === 20000 &&
    peerRecoveryPlan({ polite: true, attempts: 0, recreations: PEER_RECREATE_MAX, state: "failed" }).action === "giveup" &&
    peerRecoveryPlan({ polite: false, attempts: 0, recreations: 0, state: "connected" }).action === "none" &&
    peerRecreateDelayMs(0) === 5000 && peerRecreateDelayMs(1) === 15000 &&
    peerRecreateDelayMs(2) === 45000 && peerRecreateDelayMs(9) === 45000);
  check("59 cliente: recria preservando assistir, conectado renova orcamento",
    appA.includes("function recreatePeer(peer, force = false)") &&
    appA.includes("const fresh = ensurePeer(peer.id, carry);") &&
    appA.includes("syncOutgoingVideo(fresh); // assistir/tela/câmera como estavam") &&
    appA.includes("peer.recreations = 0; // conectou: orçamento de recriação renova (59)") &&
    appA.includes('pc.connectionState === "failed"'));

  // item 74: dispositivo que some desliga
  check("74 sumiu: em uso fora da lista desliga; escolhido voltou troca; sem ids nao mexe",
    deviceGonePlan({ currentId: "a1", chosenId: "", deviceIds: ["a2"] }) === "turn-off" &&
    deviceGonePlan({ currentId: "a1", chosenId: "a2", deviceIds: ["a2"] }) === "turn-off" &&
    deviceGonePlan({ currentId: "a1", chosenId: "a2", deviceIds: ["a1", "a2"] }) === "switch-chosen" &&
    deviceGonePlan({ currentId: "a1", chosenId: "a1", deviceIds: ["a1"] }) === "none" &&
    deviceGonePlan({ currentId: "a1", chosenId: "", deviceIds: ["", ""] }) === "none" &&
    deviceGonePlan({ currentId: "", chosenId: "a2", deviceIds: ["a2"] }) === "none");
  check("74 cliente: mic/camera somem desligam com aviso, sem abrir padrao; desmutar religa",
    appA.includes("function handleMicLost()") &&
    appA.includes("function handleCameraLost()") &&
    appA.includes('if (plan === "turn-off") handleMicLost();') &&
    appA.includes('if (plan === "turn-off") handleCameraLost();') &&
    !appA.includes("passei para o padrão sem sair da sala") &&
    !appA.includes("passei para a padrão sem sair da sala") &&
    appA.includes("desmutar é o pedido da pessoa — só agora captura de novo") &&
    appA.includes("rawTrack.onended = () => {") &&
    appA.includes("watchCameraTrackEnded(stream); // sumiu: desliga e avisa (74)"));
  check("74 cliente: devicechange repetido serializa e avisa volta uma vez",
    appA.includes("if (deviceChangeRunning) { deviceChangeQueued = true; return; }") &&
    appA.includes("voice.micLostNotified = true;"));
  check("irmaos: parar camera/tela invalida abertura/troca em voo",
    appA.includes("voice.camGen++; // abertura/troca em voo não ressuscita a câmera") &&
    appA.includes("voice.screenGen++; // abertura em voo não ressuscita a tela") &&
    appA.includes("voice.camStream !== replacingStream"));
}

// --- travamentos pacote 3 frente B (37/41/57/58/63/64/65/66/67/68/69/70) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const appB = norm("web/app.js");
  const swB = norm("web/sw.js");
  const htmlB = norm("web/index.html");
  const rsB = norm("src/main.rs");

  // item 37: timeout em todo fetch + cancelar upload
  check("37 prazos: config/health curtos, upload/backup longos mas finitos",
    fetchTimeoutFor("config") === 10000 && fetchTimeoutFor("health") === 10000 &&
    fetchTimeoutFor("upload") === 120000 && fetchTimeoutFor("backup") === 120000 &&
    fetchTimeoutFor("avatar") === 60000 && fetchTimeoutFor("outro") === 30000);
  check("37 erro em portugues simples: cancelado, prazo, rede",
    fetchErrorText("upload", "AbortError", true, false).includes("cancelado por você") &&
    fetchErrorText("upload", "AbortError", false, true).includes("demorou demais") &&
    fetchErrorText("banner", "TypeError", false, false).includes("Sem conexão"));
  check("37 cliente: nenhum fetch fora do wrapper com AbortController",
    (appB.match(/await fetch\(/g) || []).length === 2 &&
    appB.includes("prazo por INATIVIDADE (60s") &&
    appB.includes("async function fetchComPrazo(") &&
    appB.includes("new AbortController()") &&
    appB.includes('fetchJsonComPrazo("/api/config"') &&
    appB.includes('fetchJsonComPrazo("/api/banner"') &&
    appB.includes('fetchJsonComPrazo("/api/admin/server-icon"') &&
    appB.includes('fetchComPrazo("/api/admin/backup"') &&
    appB.includes('fetchComPrazo("rnnoise.wasm"') &&
    appB.includes('"/api/health"'));
  check("37 upload: botao cancelar, fila libera em prazo/cancelamento/rede",
    appB.includes('cancelBtn.textContent = "Cancelar envio"') &&
    appB.includes("uploadAbort.abort()") &&
    appB.includes('e.code === "timeout" || e.code === "cancelled"') &&
    appB.includes("rnnoiseWasmPromise = null; // falha não fica guardada"));
  check("37 sw: navegacao/assets/api com prazo, pagina offline idem",
    swB.includes("function fetchComPrazo(req, ms)") &&
    // pos-2.29 (24): navegacao 12s (era 45s) + navigation preload;
    // offline cai cedo na tela que procura o link atual
    swB.includes("const deadline = Date.now() + 12000") &&
    !swB.includes("fetchComPrazo(req, 45000)") &&
    swB.includes("navigationPreload.enable()") &&
    swB.includes("event.preloadResponse") &&
    swB.includes("fetchComPrazo(req, 30000)") &&
    !swB.includes("event.respondWith(fetch(req))"));

  // item 41: push so confirma com OK do servidor; rotacao reenvia
  check("41 estado: inscricao sem confirmacao nunca e ativado",
    pushStatusPlan({ supported: true, hasSubscription: true, confirmed: false }) === "unconfirmed" &&
    pushStatusPlan({ supported: true, hasSubscription: true, confirmed: true }) === "on" &&
    pushStatusPlan({ supported: true, hasSubscription: false }) === "off" &&
    pushStatusPlan({ supported: true, hasSubscription: true, confirmed: true, pending: true }) === "pending" &&
    pushStatusPlan({ supported: false }) === "unsupported" &&
    // desativar: sem inscricao local ja e desativado, sem aguardar
    pushStatusPlan({ supported: true, hasSubscription: false, pending: true }) === "off");
  check("41 confirmacao vale p/ apelido+endpoint exatos",
    pushConfirmedMatches({ nick: "Rafael", endpoint: "https://x/1" }, "rafael", "https://x/1") &&
    !pushConfirmedMatches({ nick: "Rafael", endpoint: "https://x/1" }, "Bia", "https://x/1") &&
    !pushConfirmedMatches({ nick: "Rafael", endpoint: "https://x/1" }, "Rafael", "https://x/2") &&
    normalizePushConfirmed({ nick: "", endpoint: "x" }) === null &&
    normalizePushConfirmed(null) === null);
  check("41 cliente: sucesso so no push_status; sem conexao avisa e nao ativa",
    appB.includes("confirmado pelo servidor") &&
    appB.includes("as notificações NÃO foram ativadas") &&
    appB.includes("async function syncPushSubscription()") &&
    appB.includes('data.type === "fst-push-rotated"') &&
    rsB.includes('"endpoint": endpoint_now'));
  check("41 sw: pushsubscriptionchange reinscreve e avisa as janelas",
    swB.includes('addEventListener("pushsubscriptionchange"') &&
    swB.includes("fst-push-rotated"));

  // item 57: editor destrava
  check("57 cliente: salvar destrava em recusa, queda e prazo; texto fica",
    appB.includes("function unlockOpenEditor(") &&
    appB.includes("unlockOpenEditor(msg.message_id || null)") &&
    appB.includes("A conexão caiu — sua edição ficou aberta") &&
    appB.includes("O servidor não respondeu à edição") &&
    appB.includes('saveBtn.textContent = on ? "Salvando…" : "Salvar"') &&
    rsB.includes("fn err_json_edit(") && rsB.includes("fn err_json_dm_edit("));

  // item 58: historico pede de novo
  check("58 espera crescente com teto de 30s",
    historyRetryDelayMs(0) === 2000 && historyRetryDelayMs(1) === 4000 &&
    historyRetryDelayMs(2) === 8000 && historyRetryDelayMs(3) === 16000 &&
    historyRetryDelayMs(4) === 30000 && historyRetryDelayMs(99) === 30000);
  check("58 cliente: retry sem duplicar, so destino na tela, aviso+botao",
    appB.includes("function scheduleHistoryRetry(") &&
    appB.includes("historyDestIsCurrent(key)") &&
    appB.includes("data-history-retry") &&
    appB.includes("Continuo tentando sozinho"));

  // item 63: credencial so apos welcome
  check("63 plano: recusado nao grava nada; aceito grava digitado; dono so se dono",
    loginPersistPlan({ nick: "Bia", senha: "errada" }, null) === null &&
    loginPersistPlan(null, { name: "Bia" }) === null &&
    (() => { const p = loginPersistPlan(
      { nick: "Bia", senha: "certa", pin: "1234", donoSenha: "dono" },
      { name: "Bia", isOwner: false });
      return p.nick === "Bia" && p.senha === "certa" && p.pin === "1234" &&
        p.donoSenha === undefined; })() &&
    loginPersistPlan({ nick: "Rafael", donoSenha: "dono" },
      { name: "Rafael", isOwner: true }).donoSenha === "dono" &&
    loginPersistPlan({ nick: "Bia" }, { name: "Bia" }).senha === undefined);
  check("63 cliente: enter/config nao gravam apelido/senha antes do welcome",
    appB.includes("let pendingLogin = null") &&
    appB.includes("pendingLogin = { nick: newNick, at: Date.now() }") &&
    !appB.includes('settings.nick = nick;\n  saveSettings();') &&
    appB.includes("const plan = loginPersistPlan(pendingLogin,") &&
    // irmao: senha de dono nas configuracoes so grava apos owner_ok
    appB.includes("pendingOwnerLogin = senha;") &&
    appB.includes('fstStorage.setItem("fst-dono-senha", pendingOwnerLogin)'));

  // item 64: rascunho/leitura por apelido + migracao
  check("64 rascunho: separado por apelido, antigo migra p/ salvo",
    (() => {
      const legacy = { v: 1, drafts: { "chan:geral": { text: "oi", at: 5 } } };
      const byOwner = normalizeDraftsByOwner(null, legacy, "Rafael");
      return draftsForOwner(byOwner, "rafael")["chan:geral"].text === "oi" &&
        Object.keys(draftsForOwner(byOwner, "Bia")).length === 0 &&
        // sem apelido salvo, o antigo e descartado (nao vaza p/ quem logar)
        Object.keys(normalizeDraftsByOwner(null, legacy, "")).length === 0;
    })());
  check("64 rascunho: gravar um apelido nao apaga o do outro; teto de donos",
    (() => {
      let byOwner = withOwnerDrafts({}, "Rafael",
        { "chan:geral": { text: "do rafael", at: 1 } }, 1);
      byOwner = withOwnerDrafts(byOwner, "Bia",
        { "dm:rafael": { text: "da bia", at: 2 } }, 2);
      if (draftsForOwner(byOwner, "Rafael")["chan:geral"].text !== "do rafael")
        return false;
      if (draftsForOwner(byOwner, "Bia")["dm:rafael"].text !== "da bia")
        return false;
      for (let i = 0; i < 15; i++)
        byOwner = withOwnerDrafts(byOwner, "pessoa" + i,
          { "chan:geral": { text: "x" + i, at: i } }, 100 + i);
      return Object.keys(byOwner).length === 10;
    })());
  check("64 leitura: separada por apelido, migracao igual",
    (() => {
      const legacy = { channels: { geral: { id: "m1", ts: 10 } },
                       dms: {}, mentions_ts: 5, mentions_read_ids: ["m0"] };
      const byOwner = normalizeReadStateByOwner(null, legacy, "Rafael");
      const mine = readStateForOwner(byOwner, "RAFAEL");
      const other = readStateForOwner(byOwner, "Bia");
      return mine.channels.geral.id === "m1" && mine.mentions_ts === 5 &&
        Object.keys(other.channels).length === 0 &&
        Object.keys(normalizeReadStateByOwner(null, legacy, "")).length === 0;
    })() &&
    (() => {
      let byOwner = withOwnerReadState({}, "Rafael",
        { channels: { geral: { id: "m1", ts: 1 } } }, 1);
      byOwner = withOwnerReadState(byOwner, "Bia",
        { channels: { geral: { id: "m9", ts: 9 } } }, 2);
      return readStateForOwner(byOwner, "Rafael").channels.geral.id === "m1" &&
        readStateForOwner(byOwner, "Bia").channels.geral.id === "m9";
    })());
  check("64 cliente: chaves v2 por dono, antiga removida, troca no hello/welcome",
    appB.includes('"fst-drafts-v2"') && appB.includes('"fst-read-state-v2"') &&
    appB.includes('fstStorage.removeItem("fst-drafts-v1")') &&
    appB.includes('fstStorage.removeItem("fst-read-state-v1")') &&
    appB.includes("function ensureOwnerState(nick)") &&
    appB.includes("ensureOwnerState(state.name); // read_state do hello"));

  // item 65: badge fantasma ao apagar
  check("65 plano: nao-lida de outro depois do marcador desconta; minha/lida nao",
    (() => {
      const base = { myUserId: "u1", myName: "Rafael", marker: { id: "m1", ts: 100 } };
      const other = { id: "m2", author: "Bia", author_id: "u2",
                      content: "oi", timestamp: 200 };
      const mention = { ...other, id: "m3", content: "oi @Rafael" };
      const mine = { ...other, id: "m4", author: "Rafael", author_id: "u1" };
      const read = { ...other, id: "m0", timestamp: 50 };
      const system = { ...other, id: "m5", author: "Sistema",
                       author_id: "fst-system", system: true };
      return deleteUnreadPlan({ ...base, message: other }).unread &&
        !deleteUnreadPlan({ ...base, message: other }).mention &&
        deleteUnreadPlan({ ...base, message: mention }).mention &&
        !deleteUnreadPlan({ ...base, message: mine }).unread &&
        !deleteUnreadPlan({ ...base, message: read }).unread &&
        !deleteUnreadPlan({ ...base, message: system }).unread &&
        deleteUnreadPlan({ ...base, message: other, isDm: true }).unread &&
        !deleteUnreadPlan({ ...base, message: null }).unread;
    })());
  check("65 cliente+servidor: apagar desconta contador/mencoes/DM",
    appB.includes("const plan = deleteUnreadPlan({") &&
    appB.includes("state.mentionsItems = state.mentionsItems") &&
    rsB.includes('"mention_everyone": gone.mention_everyone') &&
    rsB.includes('"from_id": msg.from_id'));

  // item 66: fixada antiga visivel e desafixavel
  check("66 itens: conteudo carregado, do servidor e sem conteudo aparecem",
    (() => {
      const items = pinnedPanelItems(["a", "b", "c"],
        [{ id: "a", content: "carregada" }],
        [{ id: "b", content: "do servidor" }, { id: "a", content: "velha" }]);
      return items.length === 3 &&
        items[0].message.content === "carregada" &&
        items[1].message.content === "do servidor" &&
        items[2].id === "c" && items[2].message === null;
    })());
  check("66 cliente+servidor: pin_messages e desafixar sem mensagem",
    appB.includes("state.pinMessages") && appB.includes("pin-missing") &&
    appB.includes("Dá para desafixar pelo ✕") &&
    rsB.includes("fn pinned_channel_messages(") &&
    rsB.includes('"pin_messages": pin_messages') &&
    rsB.includes("desafixar NÃO") &&
    rsB.includes("desafixar não exige a mensagem existir"));

  // item 67: busca DM com prazo
  check("67 retry: 3 tentativas e para",
    dmSearchRetryPlan(1).retry && dmSearchRetryPlan(1).nextAttempt === 2 &&
    dmSearchRetryPlan(2).retry && !dmSearchRetryPlan(3).retry &&
    !dmSearchRetryPlan(9).retry);
  check("67 cliente: prazo, tentativa mostrada, aviso+botao, mencoes idem",
    appB.includes("function startDmSearch(") &&
    appB.includes("A busca não respondeu") &&
    appB.includes("data-search-retry") &&
    appB.includes("function requestMentionsWithRetry()"));

  // item 68: correlacao por client_msg_id
  check("68 plano: ok repetido recusado volta; confirmado nao volta",
    restorePostedPlan({ clientMsgId: "id-2", pendingIds: ["id-1", "id-2"],
      ackedIds: [], foundByText: true, identicalRecentSends: 2 }) === false &&
    restorePostedPlan({ clientMsgId: "id-1", pendingIds: [],
      ackedIds: ["id-1"], foundByText: true }) === true &&
    restorePostedPlan({ clientMsgId: "", pendingIds: [], ackedIds: [],
      foundByText: true, identicalRecentSends: 2 }) === false &&
    restorePostedPlan({ clientMsgId: "", pendingIds: [], ackedIds: [],
      foundByText: true, identicalRecentSends: 1 }) === true &&
    restorePostedPlan({ clientMsgId: "", pendingIds: [], ackedIds: [],
      foundByText: false, identicalRecentSends: 0 }) === false);
  check("68 id valido e fiação cliente+servidor (ack/restore)",
    appB.includes("client_msg_id: clientMsgId") &&
    appB.includes('case "message_ack":') &&
    rsB.includes('"event": "message_ack"') &&
    rsB.includes("fn valid_client_msg_id("));

  // item 69: contador e limite sem corte silencioso
  check("69 contador: aparece perto, bloqueia acima, conta como servidor",
    composerCharState("oi").show === false &&
    composerCharState("x".repeat(1800)).show === true &&
    composerCharState("x".repeat(2000)).over === false &&
    composerCharState("x".repeat(2001)).over === true &&
    composerCharState("x".repeat(2001)).label.includes("passou do limite") &&
    messageCharCount("  oi  ") === 2 &&
    messageCharCount("😀😀") === 2);
  check("69 cliente: sem maxlength cortando, contador e aviso ao colar",
    !htmlB.includes('id="msg-input" rows="1" placeholder="Conversar em #geral — @pessoa, #canal, :emoji, /ajuda" autocomplete="off" maxlength') &&
    htmlB.includes('id="char-counter"') &&
    appB.includes("function updateCharCounter()") &&
    appB.includes("Nada foi cortado: envie em partes") &&
    !appB.includes('<textarea maxlength="2000"'));

  // item 70: toque na notificacao navega
  check("70 destino: canal/DM validos, lixo/externo nao navega",
    parsePushDest("/?canal=geral").channelId === "geral" &&
    parsePushDest("/?dm=Bia%20Maria").nick === "Bia Maria" &&
    parsePushDest("/") === null && parsePushDest("") === null &&
    parsePushDest("https://evil.example/?canal=geral") === null &&
    parsePushDest("//evil.example/?dm=Bia") === null &&
    parsePushDest("/?canal=com%20espaco") === null);
  check("70 cliente+sw+servidor: postMessage, abertura no destino, url no push",
    appB.includes('data.type === "fst-open-dest"') &&
    appB.includes("function applyPushDest(dest)") &&
    swB.includes('client.postMessage({ type: "fst-open-dest", url },') &&
    swB.includes('"fst-open-dest-ack"') &&
    swB.includes("self.clients.openWindow(url)") &&
    rsB.includes("push_dest_url_channel(id)") &&
    rsB.includes("push_dest_url_dm(&author)"));
}



// --- travamentos pacote 3 frente C (61/62/71/72/73) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const appC = norm("web/app.js");
  const htmlC = norm("web/index.html");
  const cssC = norm("web/style.css");
  const deskJs = norm("desktop/src/main.js");
  const deskRs = norm("desktop/src-tauri/src/main.rs");

  // item 61: autoplay bloqueado tenta de novo e mostra clique p/ tocar
  check("61 autoplay: graca tenta sem aviso, depois aviso clicavel",
    ytAutoplayPlan({ hasCurrent: true, watching: true, serverPlaying: true,
      playerState: 2, msSinceApply: 500 }).action === "retry-play" &&
    ytAutoplayPlan({ hasCurrent: true, watching: true, serverPlaying: true,
      playerState: 2, msSinceApply: 500 }).showNotice === false &&
    ytAutoplayPlan({ hasCurrent: true, watching: true, serverPlaying: true,
      playerState: 5, msSinceApply: YT_AUTOPLAY_GRACE_MS + 1 }).showNotice === true &&
    ytAutoplayPlan({ hasCurrent: true, watching: true, serverPlaying: true,
      playerState: -1, msSinceApply: 99999 }).showNotice === true);
  check("61 autoplay: tocando/buffering/pausado p/ todos/fechado sem aviso",
    [1, 3, 0].every((ps) => !ytAutoplayPlan({ hasCurrent: true,
      watching: true, serverPlaying: true, playerState: ps,
      msSinceApply: 99999 }).showNotice) &&
    ytAutoplayPlan({ hasCurrent: true, watching: true,
      serverPlaying: false, playerState: 2, msSinceApply: 99999 }).action === "none" &&
    ytAutoplayPlan({ hasCurrent: false, watching: true,
      serverPlaying: true, playerState: 2, msSinceApply: 99999 }).action === "none" &&
    ytAutoplayPlan({ hasCurrent: true, watching: false,
      serverPlaying: true, playerState: 2, msSinceApply: 99999 }).action === "none");
  check("61 pausa: bloqueado nao pausa p/ todos, pausa da pessoa sincroniza",
    ytPausedEventPlan({ serverPlaying: true, playedCurrent: false,
      msSinceApply: 1000 }) === "autoplay-blocked" &&
    ytPausedEventPlan({ serverPlaying: true, playedCurrent: true,
      msSinceApply: 1000 }) === "user-pause" &&
    ytPausedEventPlan({ serverPlaying: true, playedCurrent: false,
      msSinceApply: 60000 }) === "user-pause" &&
    ytPausedEventPlan({ serverPlaying: false, playedCurrent: false,
      msSinceApply: 1000 }) === "none");
  check("61 cliente: aviso clicavel retoma sincronizado e some ao tocar",
    htmlC.includes('id="yt-tap-play"') &&
    htmlC.includes("Clique para tocar") &&
    cssC.includes("#yt-tap-play {") &&
    appC.includes('$("yt-tap-play").addEventListener("click"') &&
    appC.includes("function resumeYtSynced()") &&
    appC.includes("yt.player.seekTo(expected, true)") &&
    appC.includes("hideYtTapPlay(); // tocou: aviso some (61)") &&
    appC.includes('plan === "autoplay-blocked"') &&
    appC.includes("const plan = ytAutoplayPlan({"));
  check("2.19.3 toggle: tocando pausa p/ todos, pausado toca, sem video nada",
    ytTogglePlan({ hasCurrent: true, serverPlaying: true }) === "pause" &&
    ytTogglePlan({ hasCurrent: true, serverPlaying: false }) === "play" &&
    ytTogglePlan({ hasCurrent: false, serverPlaying: true }) === "none");
  check("2.19.3 overlay: so bloqueado de verdade, nunca tocando/buffering",
    ytOverlayShouldShow({ hasCurrent: true, watching: true, serverPlaying: true, playerState: 2 }) === true &&
    ytOverlayShouldShow({ hasCurrent: true, watching: true, serverPlaying: true, playerState: 1 }) === false &&
    ytOverlayShouldShow({ hasCurrent: true, watching: true, serverPlaying: true, playerState: 3 }) === false &&
    ytOverlayShouldShow({ hasCurrent: true, watching: true, serverPlaying: false, playerState: 2 }) === false &&
    ytOverlayShouldShow({ hasCurrent: false, watching: true, serverPlaying: true, playerState: 2 }) === false);
  check("2.19.3 cliente: botao cabecalho, espaco, overlay nao rouba pause",
    htmlC.includes('id="yt-playpause"') &&
    appC.includes('$("yt-playpause").addEventListener("click", toggleYtPlayPause)') &&
    appC.includes("function toggleYtPlayPause()") &&
    appC.includes('sendYtControl("pause", pos)') &&
    appC.includes("ytSpaceShouldToggle({") &&
    appC.includes("code: e.code") &&
    appC.includes("if (ps === 1 || ps === 3) { toggleYtPlayPause(); return; }"));
  check("61 irmao: ended duplicado continua barrado, embed pulando sem aviso",
    ytEndedShouldReport({ now: 10000, applyingUntil: 0, key: "a",
      lastKey: "a", hasPlayer: true }) === false &&
    appC.includes("if (!yt.embedSkipTimer) {"));

  // item 62: API com prazo/retry, link nao se perde, debounce
  check("62 api: prazo finito, retry limitado com espera crescente",
    YT_API_TIMEOUT_MS === 12000 && YT_API_MAX_ATTEMPTS === 3 &&
    ytApiRetryDelayMs(1) === 2000 && ytApiRetryDelayMs(2) === 4000 &&
    ytApiRetryDelayMs(3) === 8000 && ytApiRetryDelayMs(99) === 10000 &&
    ytApiLoadPlan({ loaded: true }) === "create" &&
    ytApiLoadPlan({ loading: true, attempts: 1 }) === "wait" &&
    ytApiLoadPlan({ attempts: 0 }) === "load" &&
    ytApiLoadPlan({ attempts: YT_API_MAX_ATTEMPTS }) === "giveup" &&
    ytApiLoadPlan({ attempts: 99, manual: true }) === "load");
  check("62 submit: so limpa se enviou; offline/sem entrar mantem link",
    ytSubmitPlan({ url: "https://youtu.be/x", authed: true,
      connected: true, now: 1000 }).ok === true &&
    ytSubmitPlan({ url: "https://youtu.be/x", authed: true,
      connected: false, now: 1000 }).reason === "offline" &&
    ytSubmitPlan({ url: "https://youtu.be/x", authed: true,
      connected: false, now: 1000 }).clearField === false &&
    ytSubmitPlan({ url: "https://youtu.be/x", authed: false,
      connected: true, now: 1000 }).clearField === false &&
    ytSubmitPlan({ url: " ", authed: true, connected: true }).reason === "empty");
  check("62 submit: clique duplo mesmo link nao duplica, depois vale",
    ytSubmitPlan({ url: "https://youtu.be/x", authed: true, connected: true,
      now: 2000, lastUrl: "https://youtu.be/x", lastAt: 1000 }).reason === "duplicate" &&
    ytSubmitPlan({ url: "https://youtu.be/x", authed: true, connected: true,
      now: 1000 + YT_SUBMIT_DEDUP_MS, lastUrl: "https://youtu.be/x",
      lastAt: 1000 }).ok === true &&
    ytSubmitPlan({ url: "https://youtu.be/y", authed: true, connected: true,
      now: 2000, lastUrl: "https://youtu.be/x", lastAt: 1000 }).ok === true);
  check("62 cliente: api onerror/timeout/retry manual, player morto recria",
    appC.includes("tag.onerror = fail;") &&
    appC.includes("yt.apiTimer = setTimeout(fail, YT_API_TIMEOUT_MS);") &&
    appC.includes('$("yt-api-retry").addEventListener("click"') &&
    appC.includes("if (yt.player) destroyLocalYtPlayer(); // player morto recria do zero") &&
    htmlC.includes('id="yt-api-error"') &&
    appC.includes("O player do YouTube não respondeu"));
  check("62 cliente: campo so limpa apos send, recusado volta, skip idempotente",
    appC.includes('if (!send({ event: kind === "now" ? "yt_play_now" : "yt_enqueue", url }))') &&
    appC.indexOf('if (!send({ event: kind === "now"') <
      appC.indexOf('$("yt-url").value = ""; // só agora: enviou de verdade (62)') &&
    appC.includes('if (!$("yt-url").value) $("yt-url").value = yt.pendingSubmit.url;') &&
    appC.includes("if (cur && cur.id) payload.item_id = cur.id;") &&
    appC.includes("yt.pendingSubmit = null; // servidor refletiu o envio (62)"));

  // item 71: estado em voz velho nao adia atualizacao
  check("71 plano: fora de voz avisa, em voz avisa, volta pendente espera join",
    appVoiceNotifyPlan({ inVoice: false, wantVoice: false }) === false &&
    appVoiceNotifyPlan({ inVoice: true, wantVoice: false }) === true &&
    appVoiceNotifyPlan({ inVoice: false, wantVoice: true }) === null);
  check("71 cliente: avisa ao carregar, no welcome, ao sair e no pagehide",
    appC.includes("notifyAppVoiceState(false);\n  window.addEventListener(\"pagehide\"") &&
    appC.includes("const plan = appVoiceNotifyPlan({ inVoice: !!voice.channelId,") &&
    appC.includes("notifyAppVoiceState(!!voice.channelId);") &&
    appC.includes("notifyAppVoiceState(true);") &&
    appC.includes("notifyAppVoiceState(false);") &&
    appC.includes("releaseVoiceWakeLock();"));
  check("71 desktop: navegacao zera, primeiro fora-de-voz age, foco dispara",
    deskRs.includes("fn zerar_estado_voz(motivo: &str)") &&
    deskRs.includes(".on_page_load(|webview, payload|") &&
    deskRs.includes("payload.event() == PageLoadEvent::Started") &&
    deskRs.includes('zerar_estado_voz("conectar em outro endereço");') &&
    deskRs.includes("if in_voice || anterior == Some(false)") &&
    deskRs.includes("disparar_atualizacao_pendente(window.app_handle());") &&
    // capability nao mudou: nenhum comando novo p/ pagina
    !deskRs.includes("allow-zerar"));

  // item 72: conectar manual que falha retoma a busca
  check("72 desktop: falha manual retoma busca no ritmo normal",
    deskJs.includes("function retomarBuscaLink(motivo)") &&
    deskJs.includes("const buscaEstavaAtiva = buscaLinkAtiva;") &&
    deskJs.includes("if (buscaEstavaAtiva) retomarBuscaLink(String(e));") &&
    deskJs.includes("agendarBusca(geracao, 2)") &&
    deskJs.includes("let buscaLinkAtiva = false;"));
  check("72 desktop: endereco https morto nao navega, busca com prazo",
    deskJs.includes('url.startsWith("https://")') &&
    deskJs.includes("await servidorResponde(url)") &&
    deskJs.includes("fetchTextoComTimeout(") &&
    deskJs.includes("setTimeout(init, buscaLinkIntervalo(initTentativas));"));

  // item 73: modificador/combo/mouse-mute recusados com explicacao
  check("73 captura: modificador sozinho recusa e continua esperando",
    ["ControlLeft", "ShiftRight", "AltLeft", "MetaLeft"].every((code) => {
      const plan = shortcutCapturePlan({ kind: "ptt", code, key: "Control" });
      return !plan.ok && plan.keepCapturing && plan.reason === "modifier" &&
        plan.message.includes("não funciona");
    }));
  check("73 captura: combo Ctrl+V/Shift+V recusa explicando tecla so",
    shortcutCapturePlan({ kind: "ptt", code: "KeyV", key: "v",
      ctrlKey: true }).reason === "combo" &&
    shortcutCapturePlan({ kind: "mute", code: "KeyV", key: "V",
      shiftKey: true }).reason === "combo" &&
    shortcutCapturePlan({ kind: "deafen", code: "F9", key: "F9",
      altKey: true }).message.includes("uma tecla só"));
  check("73 captura: tecla valida vale p/ ptt/mutar/ensurdecer",
    ["ptt", "mute", "deafen"].every((kind) =>
      shortcutCapturePlan({ kind, code: "KeyV", key: "v" }).ok &&
      shortcutCapturePlan({ kind, code: "F9", key: "F9" }).ok) &&
    shortcutCapturePlan({ kind: "ptt", code: "KeyV", key: "v" }).label === "V" &&
    globalShortcutSupportedCode("Numpad1") &&
    // 2.40.0 itens 5/6/13: Space/Enter/Tab/setas/CapsLock/
    // NumpadEqual fora; Delete/PrintScreen/Numpad ops dentro.
    !globalShortcutSupportedCode("Space") &&
    !globalShortcutSupportedCode("Enter") &&
    !globalShortcutSupportedCode("CapsLock") &&
    !globalShortcutSupportedCode("NumpadEqual") &&
    !globalShortcutSupportedCode("ArrowUp") &&
    !globalShortcutSupportedCode("ControlLeft") &&
    globalShortcutSupportedCode("Delete") &&
    globalShortcutSupportedCode("PrintScreen") &&
    globalShortcutSupportedCode("NumpadAdd") &&
    !globalShortcutSupportedCode("Mouse4"));
  check("73 captura: exotica e Delete no PTT recusam sem salvar",
    shortcutCapturePlan({ kind: "ptt", code: "Delete", key: "Delete" }).reason === "delete-ptt" &&
    shortcutCapturePlan({ kind: "mute", code: "PrintScreen",
      key: "PrintScreen" }).ok === true &&
    shortcutCapturePlan({ kind: "mute", code: "Space",
      key: " " }).ok === false &&
    shortcutCapturePlan({ kind: "mute", code: "IntlBackslash",
      key: "\\" }).keepCapturing === true);
  check("73 mouse: so PTT; mutar/ensurdecer recusa explicando",
    shortcutMouseCapturePlan("ptt").ok === true &&
    shortcutMouseCapturePlan("mute").ok === false &&
    shortcutMouseCapturePlan("deafen").message.includes("apertar-para-falar") &&
    savedShortcutProblem("ptt", "Mouse4") === "" &&
    savedShortcutProblem("mute", "Mouse4") !== "" &&
    savedShortcutProblem("ptt", "ControlLeft") !== "" &&
    savedShortcutProblem("ptt", "KeyV") === "" &&
    savedShortcutProblem("mute", "") === "");
  check("73 cliente+desktop: captura nao salva invalido, app avisa legado",
    appC.includes("const plan = shortcutCapturePlan({ kind, code: e.code, key: e.key,") &&
    appC.includes("const mousePlan = shortcutMouseCapturePlan(capturingShortcut);") &&
    appC.includes("const problem = savedShortcutProblem(kind, settings[meta.codeKey]);") &&
    deskRs.includes("não funciona fora do aplicativo — escolha uma tecla só") &&
    !deskRs.includes("acelerador_de_codigo(&mute).unwrap_or_default()"));
}


// 2.12.0: anexo de DM manda o destino p/ vincular ao contexto (46)
{
  const app212 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8")
    .replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  check("2.12.0 upload de DM manda X-FST-Dm-To",
    app212.includes('headers["X-FST-Dm-To"] = encodeURIComponent(dmTo)') &&
    app212.includes('destDm ? "" : destChannel, uploadAbort.signal, destDm || ""'));
}

// 2.12.0 (pedido do Rafael): ⛶ alterna tela cheia; clicar no quadro
// expandido volta ao normal; YouTube igual; sair da voz sai da tela cheia
{
  const appFs = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8")
    .replace(/\r\n/g, "\n");
  const cssFs = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8")
    .replace(/\r\n/g, "\n");
  check("2.12.0 tela cheia alterna no botão e no quadro (tela/câmera/YT)",
    appFs.includes("function toggleFullscreen(el)") &&
    appFs.includes("isFullscreen: document.fullscreenElement === el") &&
    appFs.includes('fn: () => toggleFullscreen(tileEl)') &&
    appFs.includes('toggleFullscreen($("yt-player-wrap"))') &&
    appFs.includes("if (document.fullscreenElement === el) { toggleFullscreen(el); return; }") &&
    appFs.includes('document.addEventListener("fullscreenchange", syncFullscreenButtons)') &&
    appFs.split("el.requestFullscreen").length === 3); // só no helper + guarda
  check("2.12.0 sair da voz sai da tela cheia; rodapé alcançável em tela cheia",
    appFs.includes('document.fullscreenElement.classList.contains("tile")') &&
    cssFs.includes(".tile:fullscreen .tile-foot { opacity: 1; }"));
}

// --- pacote 5 acabamento 2.13.0 (itens 5,6,7,9,10,12-29,75-80) ---
{
  const app213 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8").replace(/\r\n/g, "\n");
  const css213 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8").replace(/\r\n/g, "\n");
  const html213 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8").replace(/\r\n/g, "\n");
  check("2.13.0 pilula enxuta + menu da pessoa (5)",
    app213.includes("tile-more-btn") && app213.includes('className: "tile-menu"') &&
    css213.includes(".tile-menu")); // .vol-group morta removida 2.24.0 item 38
  check("2.13.0 menu/emoji dentro da tela, toast selecionavel (6,7)",
    app213.includes("function positionFloating(") &&
    // pos-2.29 (24): toast deixou de atravessar o clique de
    // proposito — texto selecionavel/copiavel e X dispensa,
    // mouse/foco pausa o prazo (antes pointer-events:none)
    css213.includes("bottom: calc(112px + var(--safe-bottom, 0px) +") &&
    css213.includes("pointer-events: auto") &&
    app213.includes("function dismissToast()") &&
    app213.includes('el.querySelector("#toast-close")') &&
    app213.includes('el.addEventListener("mouseenter", () => pauseToastTimer({ cap: true }))'));
  check("2.13.0 membros sobreposto, busca lupa, status (9)",
    app213.includes('classList.toggle("members-overlay"') && html213.includes('id="members-veil"') &&
    app213.includes("isMembersOverlayWidth()") && css213.includes(".members-overlay"));
  check("2.13.0 palco celular menu mais (10)",
    html213.includes('id="vc-more"') && html213.includes('id="stage-more-menu"') &&
    app213.includes("syncStageControlsReserve") && css213.includes(".stage-more-menu"));
  check("2.13.0 tooltip unico, composer, foco teclado (12,13,14)",
    app213.includes("function watchTooltips()") && app213.includes("function setTip(") &&
    css213.includes("--composer-inset") && css213.includes(":focus-visible"));
  check("2.13.0 alvos/contraste/degrade/reticencias/avatar/safe-area (15-20)",
    css213.includes("pointer: coarse") && css213.includes("safe-area-inset") &&
    html213.includes("viewport-fit=cover") && css213.includes("text-overflow: ellipsis"));
  check("2.13.0 sem roxo, admin, chamada, vazios, anexo (21-25)",
    css213.includes(".empty-state") && app213.includes("empty-state") &&
    // 2.17.0 (item 23): molde e #voice-alone-empty eram mortos, saíram
    !html213.includes('id="empty-state-template"') &&
    !html213.includes('id="voice-alone-empty"'));
  check("2.13.0 acabamento 26-29",
    html213.includes('id="dono-label"') && html213.includes('id="drawer-badge"') &&
    css213.includes("prefers-reduced-motion"));
  check("2.13.0 vazamentos/reconciliacao/categoria/lido/paineis/regras (75-80)",
    app213.includes("reconcileKeyedChildren") && app213.includes("cat-unread-badge") &&
    app213.includes("refreshOpenPanels()") && app213.includes("rules_updated") &&
    app213.includes("focusComposer()"));
}

// --- correcao 2.13.1: regressoes dos prints do Rafael (21:22) ---
{
  check("2.13.1 isAfkRoom: marcada, configurada, normal e null",
    isAfkRoom({ id: "a", afk: true }, null) === true &&
    isAfkRoom({ id: "a" }, "a") === true &&
    isAfkRoom({ id: "a" }, "b") === false &&
    isAfkRoom(null, "a") === false &&
    isAfkRoom(undefined, undefined) === false);
  const app2131 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8")
    .replace(/\r\n/g, "\n");
  const css2131 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8")
    .replace(/\r\n/g, "\n");
  check("2.13.1 palco: dica flutua, grade preenche (quadro unico grande)",
    css2131.includes(".voice-alone-hint {\n  position: absolute;") &&
    css2131.includes("minmax(min(240px, 100%), 1fr)"));
  check("2.13.1 controles: uma fileira centrada, Sair inteiro, rotulo inline",
    css2131.includes("#stage-controls {\n  flex-wrap: nowrap; justify-content: center;") &&
    css2131.includes("#stage-controls .vc-btn.big.leave-pill") &&
    css2131.includes("#stage-controls > .quality-label") &&
    app2131.includes('label.classList.add("stage-more-row", "stage-more-item")'));
  check("2.13.1 tooltip pilula horizontal + ancora nas bordas",
    css2131.includes("[data-tip]::after {\n  width: max-content;") &&
    app2131.includes('el.classList.toggle("tip-left"') &&
    app2131.includes('el.classList.toggle("tip-right"'));
  check("2.13.1 cabecalhos sem margem negativa nem corte (YT/voz/chat)",
    css2131.includes("#voice-stage-head, #yt-head {\n  margin: 0 0 8px;") &&
    css2131.includes("#yt-head .quality-label input[type=\"range\"]") &&
    css2131.includes("#chat-header h2 {"));
  // Analise estatica: toda funcao chamada no app.js existe (pega o
  // "isAfkRoom is not defined" e irmaos). Remove comentarios, strings,
  // templates (mantendo ${}) e regex; coleta declaracoes e parametros;
  // o que sobra chamado e nao declarado/builtin reprova.
  const stripJs = (src) => {
    let out = "", i = 0, state = "code";
    const tpl = [];
    while (i < src.length) {
      const c = src[i], n = src[i + 1] || "";
      if (state === "code") {
        if (c === "/" && n === "/") { state = "line"; out += "  "; i += 2; continue; }
        if (c === "/" && n === "*") { state = "block"; out += "  "; i += 2; continue; }
        if (c === "/" && /(^|[=(:,;!&|?{}\[\n]|\breturn|\btypeof|\bcase)\s*$/.test(out.slice(-12))) { state = "regex"; out += " "; i++; continue; }
        if (c === '"' || c === "'") { state = c; out += " "; i++; continue; }
        if (c === "`") { state = "tpl"; out += " "; i++; continue; }
        if (c === "}" && tpl.length && tpl[tpl.length - 1] === 0) { tpl.pop(); state = "tpl"; out += " "; i++; continue; }
        if (c === "{" && tpl.length) tpl[tpl.length - 1]++;
        if (c === "}" && tpl.length) tpl[tpl.length - 1]--;
        out += c; i++; continue;
      }
      if (state === "line") { out += c === "\n" ? "\n" : " "; if (c === "\n") state = "code"; i++; continue; }
      if (state === "block") {
        if (c === "*" && n === "/") { state = "code"; out += "  "; i += 2; }
        else { out += c === "\n" ? "\n" : " "; i++; }
        continue;
      }
      if (state === '"' || state === "'") {
        if (c === "\\") { out += "  "; i += 2; }
        else { if (c === state) state = "code"; out += c === "\n" ? "\n" : " "; i++; }
        continue;
      }
      if (state === "regex" || state === "regexclass") {
        if (c === "\\") { out += "  "; i += 2; continue; }
        if (state === "regex" && c === "[") { state = "regexclass"; out += " "; i++; continue; }
        if (state === "regexclass" && c === "]") { state = "regex"; out += " "; i++; continue; }
        if (state === "regex" && c === "/") {
          state = "code"; out += " "; i++;
          while (i < src.length && /[a-z]/i.test(src[i])) { out += " "; i++; }
          continue;
        }
        if (c === "\n") state = "code";
        out += c === "\n" ? "\n" : " "; i++; continue;
      }
      if (c === "\\") { out += "  "; i += 2; continue; }
      if (c === "`") { state = "code"; out += " "; i++; continue; }
      if (c === "$" && n === "{") { tpl.push(0); state = "code"; out += "  "; i += 2; continue; }
      out += c === "\n" ? "\n" : " "; i++;
    }
    return out;
  };
  const code2131 = stripJs(app2131);
  const declared2131 = new Set();
  for (const m of code2131.matchAll(/\bfunction\s*\*?\s*([A-Za-z_$][\w$]*)/g)) declared2131.add(m[1]);
  for (const m of code2131.matchAll(/\bclass\s+([A-Za-z_$][\w$]*)/g)) declared2131.add(m[1]);
  for (const m of code2131.matchAll(/\b(?:const|let|var)\s+([^;=]+?)(?==|;|\bin\b|\bof\b)/g))
    for (const id of m[1].matchAll(/[A-Za-z_$][\w$]*/g)) declared2131.add(id[0]);
  for (const m of code2131.matchAll(/\(([^()]*)\)\s*=>/g))
    for (const id of m[1].matchAll(/[A-Za-z_$][\w$]*/g)) declared2131.add(id[0]);
  for (const m of code2131.matchAll(/\bfunction\s*\*?\s*[A-Za-z_$][\w$]*\s*\(([^()]*)\)/g))
    for (const id of m[1].matchAll(/[A-Za-z_$][\w$]*/g)) declared2131.add(id[0]);
  for (const m of code2131.matchAll(/(?<![\w$.])([A-Za-z_$][\w$]*)\s*=>/g)) declared2131.add(m[1]);
  for (const m of code2131.matchAll(/\bcatch\s*\(\s*([A-Za-z_$][\w$]*)/g)) declared2131.add(m[1]);
  // 2.17.0: método de objeto (getItem(k) { ... }) é definição, não chamada
  for (const m of code2131.matchAll(/^\s{2,}([A-Za-z_$][\w$]*)\([^)]*\)\s*\{/gm)) declared2131.add(m[1]);
  const builtins2131 = new Set(("if for while switch catch return typeof instanceof in of new delete void await yield async " +
    "console Math JSON Object Array String Number Boolean Promise Set Map WeakMap WeakSet Symbol BigInt Date RegExp Error TypeError RangeError SyntaxError " +
    "parseInt parseFloat isNaN isFinite encodeURIComponent decodeURIComponent encodeURI decodeURI setTimeout clearTimeout setInterval clearInterval " +
    "requestAnimationFrame cancelAnimationFrame fetch URL URLSearchParams FormData Blob File FileReader Image Audio Option Worker WebSocket MediaMetadata " +
    "document window navigator location history localStorage sessionStorage crypto performance alert confirm prompt " +
    "IntersectionObserver ResizeObserver MutationObserver AudioContext webkitAudioContext MediaRecorder MediaStream RTCPeerConnection " +
    "RTCSessionDescription RTCIceCandidate AudioWorkletNode Notification Event CustomEvent AbortController " +
    "TextEncoder TextDecoder Uint8Array Uint16Array Uint32Array Int8Array Float32Array ArrayBuffer DataView queueMicrotask structuredClone " +
    "XMLHttpRequest atob btoa getComputedStyle matchMedia scrollTo indexedDB caches self globalThis undefined NaN Infinity").split(/\s+/));
  const missing2131 = [...new Set(
    [...code2131.matchAll(/(?<![\w$.])([A-Za-z_$][\w$]*)\s*\(/g)]
      .map((m) => m[1])
      .filter((name) => !declared2131.has(name) && !builtins2131.has(name)))];
  check("2.13.1 app.js sem chamada a funcao nao definida" +
      (missing2131.length ? " (faltam: " + missing2131.join(", ") + ")" : ""),
    missing2131.length === 0);
}

// --- correcao 2.14.0: pacote 1 pos-auditoria (1,2,6,8,10,Novo A/B) ---
{
  const app214 = fs.readFileSync(path.join(dir, "web", "app.js"), "utf8").replace(/\r\n/g, "\n");
  const css214 = fs.readFileSync(path.join(dir, "web", "style.css"), "utf8").replace(/\r\n/g, "\n");
  const html214 = fs.readFileSync(path.join(dir, "web", "index.html"), "utf8").replace(/\r\n/g, "\n");
  check("2.14.0 membros: coluna >1100, overlay+veu so <=1100 aberto (1)",
    membersLayoutPlan({ overlayWidth: false, membersOpen: true, membersMobileOpen: true }).overlay === false &&
    membersLayoutPlan({ overlayWidth: false, membersOpen: true }).visible === true &&
    membersLayoutPlan({ overlayWidth: false, membersOpen: false }).visible === false &&
    membersLayoutPlan({ overlayWidth: true, membersOpen: true, membersMobileOpen: false }).visible === false &&
    membersLayoutPlan({ overlayWidth: true, membersMobileOpen: true }).veil === true);
  check("2.14.0 membros: HTML sem overlay fixo, com veu/fechar/linhas (1)",
    html214.includes('<aside id="member-list" aria-label="Membros">') &&
    !html214.includes('id="member-list" class="members-overlay"') &&
    html214.includes('id="members-close"') && html214.includes('id="member-rows"') &&
    app214.includes('$("members-veil")?.addEventListener("click", closeMembersOverlay)') &&
    css214.includes("@media (min-width: 1101px)") &&
    css214.includes("body.members-overlay-open #member-list,"));
  check("2.14.0 menu palco: fora da barra, configuracoes vai e volta (2)",
    html214.indexOf('id="stage-more-menu"') > html214.indexOf('id="vs-leave"') &&
    app214.includes('const settingsBtn = $("vc-settings");') &&
    app214.includes("menu.appendChild(settingsBtn)") &&
    !html214.includes('id="stage-controls"') &&
    css214.includes("#stage-more-menu .stage-more-settings {") &&
    css214.includes("#stage-controls > #vc-settings .stage-more-settings-label { display: none; }") &&
    css214.includes("#vc-more { display: none !important; }"));
  check("2.14.0 menus flutuantes: altura pelo conteudo, sem esticar (2,6)",
    app214.includes('el.style.bottom = "auto";') &&
    app214.includes('el.style.right = "auto";') &&
    app214.includes('el.style.height = "auto";') &&
    css214.includes(".stage-more-menu { height: auto; bottom: auto; right: auto; }"));
  check("2.14.0 menu da pessoa: botao com estilo, menu dentro da tela (6)",
    app214.includes('class="tile-more-btn tile-menu-btn"') &&
    css214.includes(".tile-more-btn {") &&
    css214.includes("#context-menu.tile-menu {"));
  check("2.14.0 cabecalho YouTube cabe em 360/390 e palco estreito (8)",
    html214.includes('class="yt-vol-label"') &&
    css214.includes("@container (max-width: 620px)") &&
    css214.includes("@container (max-width: 400px)") &&
    css214.includes("#yt-head .vc-btn { width: 33px; }") &&
    css214.includes(".yt-vol-label { display: none; }"));
  check("2.14.0 contraste degrade escuro + dono na pilula escura (10)",
    css214.includes("--bg-3: rgba(8,8,12,.72);") &&
    css214.includes(".tile-foot .owner-name {") &&
    css214.includes("color: #f0b232 !important;"));
  check("2.14.0 YouTube compacto sem video na voz (Novo A)",
    ytPanelCompact({ panelOpen: true, inVoice: true, hasCurrent: false }) === true &&
    ytPanelCompact({ panelOpen: true, inVoice: true, hasCurrent: true }) === false &&
    ytPanelCompact({ panelOpen: true, inVoice: false, hasCurrent: false }) === false &&
    ytPanelCompact({ panelOpen: false, inVoice: true, hasCurrent: false }) === false &&
    app214.includes('classList.toggle("yt-compact"') &&
    css214.includes("#yt-panel.yt-compact { flex: 0 0 auto; }") &&
    css214.includes("#stage-body.focus-yt:has(> #yt-panel.yt-compact) #voice-stage"));
  check("2.14.0 sliders com respiro, bolinha sem corte (Novo B)",
    css214.includes('input[type="range"] {') &&
    css214.includes("#yt-volume { margin-inline: 5px; }") &&
    css214.includes(".set-label input[type=\"range\"] { width: calc(100% - 8px); }") &&
    css214.includes(".ctx-slider input[type=\"range\"],"));
  check("2.14.0 Onix continua padrao e intacto",
    html214.includes('|| "onix"') &&
    css214.includes("--bg-2: #000; --bg-3: #171717;"));
}


// --- correcoes pos-auditoria pacote 2 (2.15.0, itens 3,4,5,7,9,11,12) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const css215 = norm("web/style.css");
  const app215 = norm("web/app.js");
  const html215 = norm("web/index.html");
  const main215 = norm("src/main.rs");
  const readme215 = norm("README.md");
  const cap215 = fs.existsSync(path.join(dir,
    "desktop/src-tauri/capabilities/remote-fst.json"))
    ? norm("desktop/src-tauri/capabilities/remote-fst.json") : "";

  // item 3: editar texto nao pede aceite novo; versao acima, sim
  const rulesPrev = { rules_enabled: true, rules_text: "Sem spam.", rules_version: 2 };
  check("2.15.0 regras: texto editado sem versao nova nao trava quem aceitou (3)",
    rulesLiveDecision({ prev: rulesPrev,
      next: { ...rulesPrev, rules_text: "Sem spam nem flood." },
      acceptedVersion: 2 }).pending === false &&
    rulesLiveDecision({ prev: rulesPrev,
      next: { ...rulesPrev, rules_version: 3 },
      acceptedVersion: 2 }).pending === true &&
    rulesLiveDecision({ prev: rulesPrev,
      next: { ...rulesPrev, rules_version: 3 },
      acceptedVersion: 3 }).pending === false &&
    rulesLiveDecision({ prev: rulesPrev,
      next: { ...rulesPrev, rules_enabled: false },
      acceptedVersion: 0 }).pending === false &&
    rulesLiveDecision({ prev: rulesPrev, next: rulesPrev,
      acceptedVersion: 0, explicitPending: false }).pending === false);
  check("2.15.0 regras: servidor so sobe versao com pedir-de-novo/religar, sem derrubar voz (3)",
    main215.includes("let turned_back_on = !old_enabled && has_accepters;") &&
    main215.includes('kept_in_voice') &&
    !main215.includes("voice_kicked") &&
    app215.includes("Você continua na voz/chamada; ao sair, aceite as regras") &&
    app215.includes("const inVoiceOrCall = !!voice.channelId ||") &&
    html215.includes("Editar o texto sozinho não pede aceite novo de ninguém"));

  // item 4: toda recusa de entrada desfaz o otimismo
  check("2.15.0 voz recusada: codigo manda, texto e reserva, outro codigo nao (4)",
    voiceJoinRefusal({ code: "voice_join_refused", message: "x" }) === true &&
    voiceJoinRefusal({ message: "Aceite as regras do servidor para entrar na voz." }) === true &&
    voiceJoinRefusal({ message: "Calma aí! Muitos pedidos seguidos" }) === true &&
    voiceJoinRefusal({ message: "Sala cheia: 2/2 pessoas." }) === true &&
    voiceJoinRefusal({ message: "Essa sala de voz não existe mais." }) === true &&
    voiceJoinRefusal({ code: "dm_call_refused", message: "Sala cheia" }) === false &&
    voiceJoinRefusal({ message: "Mensagem recusada pelo automod." }) === false);
  check("2.15.0 voz recusada: rollback completo + timeout de confirmacao (4)",
    app215.includes("function rollbackPendingVoiceJoin(message, opts = {})") &&
    app215.includes("A entrada na voz não foi confirmada pelo servidor. Tente de novo.") &&
    app215.includes("confirmPendingVoiceJoin(); // servidor confirmou a entrada") &&
    (main215.match(/"voice_join_refused"/g) || []).length >= 4);

  // item 5: chamada recusada encerra a fase; timeout local por fase
  check("2.15.0 chamada recusada: codigo manda, texto e reserva (5)",
    dmCallRefusal({ code: "dm_call_refused", message: "x" }) === true &&
    dmCallRefusal({ message: "📞 Linha ocupada: você ou a outra pessoa já está numa chamada." }) === true &&
    dmCallRefusal({ message: "📞 Essa chamada já acabou ou expirou." }) === true &&
    dmCallRefusal({ code: "voice_join_refused", message: "Linha ocupada" }) === false &&
    dmCallRefusal({ message: "Erro qualquer." }) === false);
  check("2.15.0 chamada: timeout local 35s/15s e aceita-sem-entrar encerra (5)",
    app215.includes('armDmCallTimeout("ringing-out", 35000)') &&
    app215.includes('armDmCallTimeout("accepting", 15000)') &&
    app215.includes("function dmCallExpiryMs(msg)") &&
    app215.includes("Não deu para entrar na chamada. Tente de novo.") &&
    (main215.match(/"dm_call_refused"/g) || []).length >= 6);

  // item 7: faixa 761-900 alternada
  check("2.15.0 palco 761-900: alternado, menu ⋯, acima de 900 lado a lado (7)",
    mobileStageChatView(761, true, false) === "stage" &&
    mobileStageChatView(800, true, true) === "chat" &&
    mobileStageChatView(900, true, false) === "stage" &&
    mobileStageChatView(901, true, true) === "both" &&
    css215.includes("@media (min-width: 761px) and (max-width: 900px)") &&
    css215.includes("body.mobile-chat-view #chat-panel {\n    width: 100%; flex: 1;") &&
    app215.includes('const STAGE_CHAT_MQ = "(max-width: 900px)";') &&
    app215.includes("sem barra embaixo do palco (igual Discord") && // 2.40.10
    !css215.includes("@media (min-width: 761px) {\n  #vc-more"));

  // item 9: pilha coerente, sem 320 inline, transitorios fecham, safe-area
  check("2.15.0 sobreposicoes: pilha documentada e sem z-index inline 320 (9)",
    css215.includes("pilha de sobreposição (única, documentada)") &&
    css215.includes(".stage-more-menu { z-index: 40; }") &&
    css215.includes("[data-tip]::after { z-index: 30; }") &&
    css215.includes("#call-modal { z-index: 170; }") &&
    !app215.includes('menu.style.zIndex = "320"') &&
    app215.includes('menu.style.zIndex = "";'));
  check("2.15.0 sobreposicoes: modal/gaveta/membros fecham transitorios (9)",
    app215.includes("function closeTransientPanels()") &&
    app215.includes("closeTransientPanels();") &&
    app215.includes("a gaveta fecha membros E soundboard") &&
    app215.includes("membros abrindo fecha soundboard/menu/"));
  const fpSafe = floatingPosition({ x: 390, y: 800, width: 280, height: 200,
    viewportW: 390, viewportH: 844, alignRight: true, preferAbove: true,
    insets: { top: 47, right: 0, bottom: 34, left: 0 } });
  const fpTop = floatingPosition({ x: 10, y: 60, width: 200, height: 300,
    viewportW: 390, viewportH: 844, insets: { top: 47, bottom: 34 } });
  check("2.15.0 menus flutuantes respeitam safe-area (9)",
    fpSafe.top >= 55 && fpSafe.top + 200 <= 844 - 42 &&
    fpSafe.maxHeight === 844 - 55 - 42 &&
    fpTop.top >= 55 &&
    app215.includes("function safeAreaInsets()") &&
    css215.includes("right: max(14px, var(--safe-right));"));

  // item 11 + Etapa D (7): ngrok so com host EXATO configurado;
  // capability do app mantem sufixo (porta de entrada) mas o Rust
  // confere a pagina contra o servidor salvo
  check("2.15.0/Etapa D ngrok host exato, sem sufixo no servidor (11/7)",
    !main215.includes('host.ends_with(".ngrok-free.app")') &&
    !main215.includes('host.ends_with(".trycloudflare.com")') &&
    !main215.includes('host.ends_with(".duckdns.org")') &&
    main215.includes("fn published_link_host()") &&
    (cap215 === "" ||
      cap215.includes('"identifier": "remote-fst"')) &&
    readme215.includes("FST_ALLOWED_HOSTS=abc123.ngrok-free.app"));

  // item 12: trava atomica/paciente + orientacao
  check("2.15.0 trava de instancia atomica, paciente e orientando apagar .lock (12)",
    main215.includes("fn create_lock_file(lock_path: &str)") &&
    main215.includes("std::fs::hard_link(&tmp_path, lock_path)") &&
    main215.includes("fn read_lock_content_patient(lock_path: &str)") &&
    main215.includes("fn release_instance_lock(lock_path: &str)") &&
    main215.includes("apague o arquivo {}.lock (ao lado do"));
}

// --- correcoes pos-auditoria pacote 3 (2.16.0, itens 13-22) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const css216 = norm("web/style.css");
  const app216 = norm("web/app.js");
  const sw216 = norm("web/sw.js");
  const main216 = norm("src/main.rs");

  // item 13: prazo so ate os cabecalhos; corpo nao corta; fetch fiel
  check("2.16.0 sw: prazo ate cabecalhos, anexo 120s, navegacao 12s (13)",
    sw216.includes("o prazo vale só até os CABEÇALHOS") &&
    sw216.includes("fetchComPrazo(req, 120000)") &&
    // pos-2.29 (24): 45s -> 12s ate os cabecalhos, com preload
    sw216.includes("const deadline = Date.now() + 12000") &&
    sw216.includes("fetchComPrazo(req, remaining)") &&
    !sw216.includes("fetchComPrazo(req, 45000)") &&
    !sw216.includes("fetchComPrazo(req, 15000)") &&
    sw216.includes("clearTimeout(timer); return resp;"));
  check("2.16.0 sw: reconstrucao preserva mode/redirect/referrer/credentials (13)",
    sw216.includes("credentials: req.credentials") &&
    sw216.includes('req.mode === "navigate" ? "follow"') &&
    sw216.includes("referrer: req.referrer") &&
    sw216.includes('req.mode !== "navigate"') &&
    sw216.includes("ngrok-free"));
  // item 14: fila cheia fecha p/ ressincronizar, descartavel cai
  check("2.16.0 fila: critico fecha, descartavel cai, sem try_send solto (14)",
    main216.includes("fn event_is_disposable") &&
    main216.includes("crítico sem lugar: fechar e ressincronizar") &&
    main216.includes("send_or_close!") &&
    (main216.match(/\.try_send\(/g) || []).length === 3 &&
    main216.includes("fn send_direct(state: &SharedState, client_id: &str, text: String)"));
  // item 15: recusas devolvem texto; canal morto volta p/ caixa
  check("2.16.0 restore: rate-limit/canal apagado-privado/longo respondem (15)",
    main216.includes("mensagem barrada pelo rate-limit") &&
    main216.includes("Este canal não está mais disponível para você") &&
    main216.includes("Este canal não está mais disponível — a mensagem não foi enviada.") &&
    main216.includes("passa do limite de 2000 caracteres") &&
    restoreDestPlan({ kind: "channel", channelKnown: false,
      currentKey: "chan:geral", restoreKey: "chan:morto" }).key === "chan:geral" &&
    restoreDestPlan({ kind: "channel", channelKnown: true,
      currentKey: "chan:geral", restoreKey: "chan:voz" }).key === "chan:voz" &&
    restoreDestPlan({ kind: "dm", channelKnown: false,
      currentKey: "chan:geral", restoreKey: "dm:bia" }).key === "dm:bia" &&
    app216.includes("O anexo não voltou junto") &&
    app216.includes("compondo num canal que foi apagado"));
  // item 16: destinatario registrado antes do snapshot, com espera
  check("2.16.0 welcome: registro antes do snapshot + fila de espera (16)",
    main216.includes("registra o destinatário ANTES do snapshot") &&
    main216.includes("*lock_std(&c.hold) = Some(Vec::new());") &&
    main216.includes("welcome primeiro, depois o que chegou") &&
    main216.indexOf("registra o destinatário ANTES") <
      // 2.21.0: snapshot ganhou `mut messages` (varreduras fora da trava)
      main216.indexOf("let (channels, mut messages, pins"));
  // item 17: tooltip acima no compositor, suprimido com CSS, 44px
  const tipBottom = tooltipPlacement({ left: 200, right: 232, top: 700,
    bottom: 732, viewWidth: 800, viewHeight: 760 });
  const tipList = tooltipPlacement({ left: 200, right: 232, top: 500,
    bottom: 532, viewWidth: 800, viewHeight: 900,
    clipTop: 100, clipBottom: 540 });
  const tipOk = tooltipPlacement({ left: 200, right: 232, top: 100,
    bottom: 132, viewWidth: 800, viewHeight: 900 });
  const tipEdge = tooltipPlacement({ left: 760, right: 792, top: 100,
    bottom: 132, viewWidth: 800, viewHeight: 900 });
  check("2.16.0 tooltip: acima no fundo/lista, ancoras nas bordas (17)",
    tipBottom.above === true && tipList.above === true &&
    tipOk.above === false && tipEdge.right === true &&
    css216.includes("#attach-btn[data-tip]::after, #emoji-btn[data-tip]::after") &&
    css216.includes("[data-tip].tooltip-suppressed::after") &&
    css216.includes(".head-btn::before, .chan-menu-btn::before") &&
    css216.includes("content: attr(data-tip);\n    width: max-content;") &&
    app216.includes("tooltipPlacement({") &&
    app216.includes('document.querySelector("[data-tip]:hover")'));
  // item 18: variantes de modal com especificidade que vence
  check("2.16.0 modais: perfil sem moldura, regras/diag 520, chamada quebra (18)",
    css216.includes(".modal.profile-card-modal {\n  padding: 0;") &&
    css216.includes(".modal.rules-modal, .modal.diag-modal") &&
    css216.includes("width: min(520px, 100%)") &&
    css216.includes(".modal.call-modal") &&
    css216.includes("flex: 1 1 140px") &&
    css216.includes("white-space: normal; overflow: visible;"));
  // item 19: avatar do ocupante nao estica; ICE encolhe
  check("2.16.0 ocupante: avatar-wrap fora do flex:1, ICE com ellipsis (19)",
    css216.includes(".occupant > span:not(.occ-icons):not(.occ-ice-warn):not(.avatar-wrap)") &&
    css216.includes(".occupant .avatar-wrap { flex: none; }") &&
    css216.includes(".occupant .occ-ice-warn {"));
  // item 20: quadro baixo sem previa/avatar, ICE acima da pilula
  check("2.16.0 quadro baixo: container query, botao clicavel, ICE sobe (20)",
    css216.includes("@container (max-height: 170px)") &&
    css216.includes(".tile.not-watching .tile-preview,") &&
    css216.includes(".tile .ice-warn { bottom: 54px; }") &&
    css216.includes("padding: 10px 10px 56px"));
  // item 21: solte para enviar e faixa, nao cobre o chat
  check("2.16.0 drop-hint faixa acima do compositor (21)",
    css216.includes("#drop-hint {\n  top: auto; right: auto; bottom: auto; left: auto; inset: auto;") &&
    css216.includes("bottom: calc(100% + 8px); height: 48px;"));
  // item 22: compositor e cabecalho encolhem sem rolagem horizontal
  check("2.16.0 chat estreito: textarea min-width 0, autor ellipsis (22)",
    css216.includes("#msg-input { flex: 1 1 auto; min-width: 0;") &&
    css216.includes("#messages { overflow-x: hidden; }") &&
    css216.includes(".msg-author {\n  flex: 0 1 auto; min-width: 0;") &&
    css216.includes(".msg-time, .msg-pin-mark, .msg-dots { flex: none;"));
}

// --- correcoes pos-auditoria pacote 4 (2.17.0, itens 23-32) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const css217 = norm("web/style.css");
  const app217 = norm("web/app.js");
  const html217 = norm("web/index.html");
  const main217 = norm("src/main.rs");

  // item 23: comeco a esquerda, fixadas compactas, mortos removidos
  check("2.17.0 vazios: channel-start no comeco, compact nas fixadas, sem mortos (23)",
    (app217.match(/empty-state channel-start msg-placeholder/g) || []).length === 2 &&
    app217.includes('class="empty-state compact panel-empty-state"') &&
    !html217.includes('id="voice-alone-empty"') &&
    !html217.includes('id="empty-state-template"') &&
    css217.includes(".head-panel .empty-state.compact"));
  // item 24: paineis preservam rolagem/foco; menu nao muda sob o cursor
  check("2.17.0 paineis/menu: captura-restaura e menu adia com cursor/foco dentro (24)",
    app217.includes("function capturePanelState(panel)") &&
    app217.includes("function restorePanelState(panel, cap)") &&
    (app217.match(/capturePanelState\(panel\)/g) || []).length >= 3 &&
    (app217.match(/restorePanelState\(panel, cap\)/g) || []).length >= 5 &&
    app217.includes('menu.matches(":hover") || (ae && menu.contains(ae))') &&
    app217.includes("contextMenuRefreshPending = true") &&
    app217.includes('menu.addEventListener("mouseleave", maybeRefresh)'));
  // item 25: invisivel nao clica; reserva constante sem salto
  check("2.17.0 palco: filho so clica visivel, reserva constante, dm-row-btn idem (25)",
    css217.includes("#stage-controls > * { pointer-events: none; }") &&
    css217.includes("#stage-wrap:hover #stage-controls > *,") &&
    css217.includes("padding-bottom: var(--stage-controls-h);\n    transition: none;") &&
    css217.includes(".dm-row-btn { pointer-events: none; }"));
  // item 26: chave VAPID trocada refaz inscricao; servidor nao confirma velha
  const vapidKey = Buffer.alloc(65, 7); vapidKey[0] = 4;
  const vapidB64 = vapidKey.toString("base64url");
  const otherKey = Buffer.alloc(65, 9); otherKey[0] = 4;
  check("2.17.0 push: chave antiga detectada/refeita, servidor recusa mismatch (26)",
    pushKeyState(vapidKey, vapidB64) === "match" &&
    pushKeyState(otherKey, vapidB64) === "mismatch" &&
    pushKeyState(null, vapidB64) === "unknown" &&
    pushKeyState(vapidKey, "") === "unknown" &&
    app217.includes("async function freshPushSubscription(reg)") &&
    app217.includes('pushSubKeyState(sub) === "mismatch"') &&
    app217.includes("vapid_public_key: state.vapidPublicKey") &&
    main217.includes('"reason": "vapid_key_mismatch"') &&
    main217.includes("404 | 410 => dead.push") &&
    main217.includes("401 | 403 => {"));
  // item 27: rede de excecao com aviso e ressincronizacao limitada
  check("2.17.0 excecao: aviso, ressincroniza no maximo 2x/min, settings sem Aplicado (27)",
    clientErrorPlan(0, true).resync === true &&
    clientErrorPlan(2, true).resync === false &&
    clientErrorPlan(0, false).warn === true &&
    clientErrorPlan(3, false).warn === false &&
    app217.includes("function reportClientError(where, err, opts = {})") &&
    app217.includes('reportClientError("evento do servidor ("') &&
    app217.includes('reportClientError("aplicar configurações", e)') &&
    app217.includes('window.addEventListener("unhandledrejection"'));
  // item 28: storage bloqueado nao mata o app e avisa
  check("2.17.0 storage: involucro seguro em tudo, aviso no init (28)",
    app217.includes("function makeSafeStorage(kind)") &&
    app217.includes('const fstStorage = makeSafeStorage("localStorage")') &&
    !/(?<![\w$])localStorage\./.test(app217) &&
    !/(?<![\w$])sessionStorage\./.test(app217) &&
    app217.includes("if (storageBlocked)"));
  // item 29: busca sem gaveta/bolinha; titulo com minimo garantido
  check("2.17.0 celular: busca so voltar+campo, titulo nao some com admin/chamada (29)",
    css217.includes("body.mobile-search-open #btn-drawer") &&
    css217.includes("body.mobile-search-open #conn-status") &&
    css217.includes("flex: 1 1 52px; min-width: 44px;") &&
    css217.includes("#chat-header .hash { display: none; }"));
  // item 30: Aplicado reserva espaco; abas admin com pista
  check("2.17.0 config/admin: pilula visibility, titulo ellipsis, degrade nas abas (30)",
    css217.includes("#settings-applied {\n  display: inline-flex; flex: none; white-space: nowrap;\n  visibility: hidden;") &&
    !html217.includes('class="settings-applied hidden"') &&
    app217.includes("function updateAdminTabsHint()") &&
    css217.includes(".admin-nav.has-more-right") &&
    css217.includes("mask-image: linear-gradient(to right"));
  // item 31: 1a mensagem com acoes dentro; 44px nao rouba vizinho
  check("2.17.0 mensagem/toque: msg-first, padding-top, ::before z-index -1 (31)",
    app217.includes('el.classList.add("msg-first")') &&
    css217.includes(".msg.msg-first .msg-actions { top: 2px; }") &&
    css217.includes("#messages { padding-top: 18px; }") &&
    css217.includes(".settings-close-x::before { z-index: -1; }")); // .hit44 morta removida 2.24.0
  // item 32: cores semanticas por variavel (claras nos temas claros)
  check("2.17.0 cores: amarelo/verde/vermelho por variavel do tema (32)",
    css217.includes(".quality-dot.warn { background: var(--yellow); }") &&
    css217.includes(".ping-indicator.good .ping-bar.on { background: var(--green); }") &&
    css217.includes(".owner-name { color: var(--yellow) !important; }") &&
    css217.includes(".tile-foot .owner-name { color: #f0b232 !important; }") &&
    css217.includes(".settings-applied, .theme-default-badge {\n  color: var(--green);") &&
    css217.includes(".occ-ice-warn { color: var(--yellow); }"));
}

// --- correcoes pos-auditoria pacote 5 FINAL (2.18.0, itens 33-45) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const css218 = norm("web/style.css");
  const app218 = norm("web/app.js");
  const html218 = norm("web/index.html");
  const main218 = norm("src/main.rs");
  const desk218 = norm("desktop/src-tauri/src/main.rs");

  // item 33: previa espera dedup e retenta vaga, sem perder o cartao
  check("2.18.0 previa: espera busca da mesma URL e retenta concorrencia (33)",
    main218.includes("let sou_buscador = {") &&
    main218.includes("if !sou_buscador {") &&
    main218.includes("let permit = loop {") &&
    main218.includes("carimbo da chegada, não do pedido") &&
    !main218.includes("excesso é descartado (sem fila infinita)"));
  // item 34: trava de Tab no modal do topo visual (chamada > regras)
  check("2.18.0 modal: topo por z-index, chamada sobre regras alcancavel (34)",
    pickTopModal([{ id: "call-modal", z: 170, dom: 4 },
                  { id: "rules-modal", z: 140, dom: 7 }]).id === "call-modal" &&
    pickTopModal([{ id: "a", z: 140, dom: 1 },
                  { id: "b", z: 140, dom: 2 }]).id === "b" &&
    pickTopModal([]) === null &&
    app218.includes("parseInt(getComputedStyle(el).zIndex, 10)") &&
    app218.includes("topOpenModal() !== modal") &&
    app218.includes("focusModalInitial(modal)"));
  // item 35: gaveta fechada fora do Tab/leitor, foco nao fica invisivel
  check("2.18.0 gaveta: inert/aria/visibility fechada, foco volta ao botao (35)",
    app218.includes("function syncDrawerA11y()") &&
    app218.includes("sidebar.inert = hiddenMobile") &&
    app218.includes('btn.setAttribute("aria-expanded"') &&
    css218.includes("visibility: hidden;\n    transition: transform .28s ease, visibility 0s linear .28s;") &&
    css218.includes("body.drawer-open #sidebar {\n    visibility: visible;"));
  // item 36: limites so contam sucesso; Argon2 1x; socket inicial 10min
  check("2.18.0 limites: canal/upload so sucesso, Argon2 1x, login 10min (36)",
    main218.includes("conta SÓ agora, com tudo validado") &&
    main218.includes("async fn reserve_upload_rate") &&
    (main218.match(/refund_upload_rate\(/g) || []).length >= 4 &&
    main218.includes("verify_credential_async(state, ip, &senha, &given).await") &&
    !main218.includes("senha.verify(&given)") && // Etapa C 17: Argon2 async
    main218.includes("const LOGIN_DEADLINE_MS: i64 = 600_000;"));
  // item 37: atalho ocupado mantem o antigo (desktop)
  check("2.18.0 atalho: ocupado/invalido mantem antigo valendo (37)",
    desk218.includes("fn fallback_atalho(") &&
    desk218.includes("mantido o atalho antigo") &&
    desk218.includes("fn atalhos_diferem(") &&
    desk218.includes("register_shortcuts(&app, &config, Some(&antigo))") &&
    desk218.includes("register_shortcuts(app, &cfg, Some(&antigo))") &&
    desk218.includes("register_shortcuts(&handle, &cfg, None)"));
  // item 38: serializacao e migracao de hash fora da trava de dados
  check("2.18.0 trava: serializa sem clone, Argon2 da migracao fora (38)",
    // pos-2.31.1 (28): snapshot clonado sob a trava (uma passada)
    // e serializacao JSON fora dela em spawn_blocking
    main218.includes("serializacao JSON FORA dela") &&
    main218.includes("serde_json::to_writer(&mut buf, &snapshot)") &&
    main218.includes("Vec::with_capacity(") &&
    main218.includes("last_serialized_bytes") &&
    !main218.includes("serde_json::to_string(&*data)") &&
    main218.includes("verified: &Credential") &&
    main218.includes("verified_stored: &str") &&
    !main218.includes("confere de novo p/ nunca migrar errado"));
  // item 39: primeiro codigo sem escolha arbitraria no legado
  check("2.18.0 primeiro codigo: ambiguo/legado nao libera arbitrario (39)",
    main218.includes("fn oldest_device_user_id") &&
    main218.includes("legado sem relogio pode ser o mais antigo") &&
    main218.includes("primeiro_codigo_aparelho_ambiguo_nao_escolhe_arbitrario"));
  // item 40: cases mortos fora, limpeza no channels_updated
  check("2.18.0 canal apagado: limpeza no diff, sem cases mortos (40)",
    JSON.stringify(removedChannelIds(
      [{ id: "geral" }, { id: "voz-afk" }], [{ id: "geral" }])) === '["voz-afk"]' &&
    removedChannelIds(null, [{ id: "x" }]).length === 0 &&
    !app218.includes('case "channel_deleted"') &&
    !app218.includes('case "bans_list"') &&
    app218.includes("removedChannelIds(state.channels, msg.channels)") &&
    app218.includes('deleteDraft("voice:" + id)'));
  // item 41: qualidade invalida normaliza, toast honesto
  check("2.18.0 qualidade: invalida cai p/ 720p30, toast so se aplicou (41)",
    normalizeScreenQuality("1080p60") === "1080p60" &&
    normalizeScreenQuality("1440p60") === "720p30" &&
    normalizeScreenQuality("") === "720p30" &&
    normalizeScreenQuality(undefined) === "720p30" &&
    app218.includes("settings = normalizeSettings(saved, defaultSettings)") &&
    app218.includes("Não consegui aplicar "));
  // item 42: .hint e .occ-name com CSS, marcadores mortos fora
  check("2.18.0 classes: hint/occ-name estilizados, marcadores mortos fora (42)",
    css218.includes("#diag-body .hint {") &&
    css218.includes(".occupant .occ-name {") &&
    css218.includes(".occupant > .quality-dot { flex: none; }") &&
    !app218.includes("toast-pass-through") &&
    !app218.includes("controls-visible") &&
    !app218.includes("composer-focused") &&
    !html218.includes("composer-wrap") &&
    !html218.includes('class="conn-status'));
  // item 43: codigo morto removido
  check("2.18.0 mortos: settings-close/blurComposer/addScreenTracks fora (43)",
    !app218.includes("blurComposerOnMobile") &&
    !app218.includes("addScreenTracksToPeer") &&
    !app218.includes('$("settings-close")') &&
    !css218.includes("#settings-close"));
  // item 44: flag da nav so depois de montar, falha tenta de novo
  check("2.18.0 config: flag apos montar, falha restaura e remonta (44)",
    app218.includes("function montarNavConfiguracoesInner(scroll)") &&
    app218.includes("settingsNavPronta = true; // so depois de montar de verdade (44)") &&
    app218.includes("scroll.replaceChildren(...originalChildren)") &&
    !app218.includes("settingsNavPronta = true;\n  const scroll"));
  // item 45: convite revogado limpa codigo, cota sem dupla, typing voz
  check("2.18.0 miudezas: convite limpo, cota 1x, typing sem speak na voz (45)",
    sessionRevokedPlan("invite_revoked").clearInviteSenha === true &&
    sessionRevokedPlan("password_changed").clearInviteSenha === false &&
    app218.includes("plan.clearInviteSenha") &&
    // 2.21.0: commit virou método da reserva (cota+memória antes do
    // corpo, ajuste ao tamanho real, commit sem contar duas vezes)
    main218.includes("fn commit(&mut self, data: &mut PersistedData)") &&
    (main218.match(/reservation\.commit\(&mut data\);/g) || []).length >= 2 &&
    (main218.match(/reservation\.adjust_to\(body\.len\(\)\)/g) || []).length >= 2 &&
    main218.includes("basta\n                // estar NA sala (2.18.0, item 45)"));
}

// 2.18.1: handleSignal devolve Promise e processa signal de verdade.
// Era síncrona: handleSignal(msg).catch(...) lançava TypeError a
// cada signal e forçava reconexão. Extrai a função real do app.js e
// dispara signals com dependências falsas.
{
  const ini = app.indexOf("function handleSignal(msg) {");
  const fim = app.indexOf("async function handleSignalNow", ini);
  const fonte = ini >= 0 && fim > ini ? app.slice(ini, fim) : "";
  const processados = [];
  const peerFake = { id: "peer-1", signalQueue: Promise.resolve() };
  const handleSignal = new Function(
    "voice", "state", "userById", "ensurePeer", "handleSignalNow",
    "signalQueuePlan",
    fonte + "\nreturn handleSignal;"
  )(
    { channelId: "voz-geral" },
    { clientId: "eu" },
    (id) => (id === "peer-1" ? { voice_channel: "voz-geral" } : null),
    () => peerFake,
    async (peer, msg) => { processados.push(msg.type); },
    signalQueuePlan
  );
  const p1 = handleSignal({ from: "peer-1", type: "description" });
  const p2 = handleSignal({ from: "peer-1", type: "candidate" });
  const p3 = handleSignal({ from: "ninguem", type: "description" });
  const p4 = handleSignal({ from: "eu", type: "description" });
  check("2.18.1 handleSignal devolve Promise (catch nao lanca)",
    [p1, p2, p3, p4].every(p => p && typeof p.catch === "function"));
  await Promise.all([p1, p2, p3, p4].map(p => p.catch(() => {})));
  check("2.18.1 signal de verdade processa na fila, na ordem",
    JSON.stringify(processados) === '["description","candidate"]',
    JSON.stringify(processados));
}

// --- Etapa A pos-2.18.1: layout/design do cliente (4,5,14,15,16,
// 30-37,65-73) — so correcoes, sem zip nesta etapa ---
{
  const normA = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n"); // Windows checkout usa CRLF
  const cssA = normA("web/style.css");
  const htmlA = normA("web/index.html");
  const appA = normA("web/app.js");
  const etapaA = cssA.slice(cssA.indexOf("Etapa A pos-2.18.1"));
  check("Etapa A CSS: bloco da etapa presente no fim do style.css",
    etapaA.length > 4000 && cssA.indexOf("Etapa A pos-2.18.1") >
      cssA.indexOf("correcoes pacote 5"));
  // 4: degraus 901-1600 + membros overlay ate 1400 + container palco
  check("Etapa A (4) palco 901-1600: colunas encolhem em degraus",
    etapaA.includes("@media (min-width: 901px) and (max-width: 1600px)") &&
    etapaA.includes("#chat-panel { width: min(340px, 36vw); }") &&
    etapaA.includes("@media (min-width: 901px) and (max-width: 1000px)") &&
    etapaA.includes("#chat-panel { width: min(264px, 31vw); }"));
  check("Etapa A (4) membros overlay ate 1400, coluna acima",
    appA.includes('const MEMBERS_OVERLAY_MQ = "(max-width: 1400px)";') &&
    etapaA.includes("@media (min-width: 901px) and (max-width: 1400px)") &&
    etapaA.includes("@media (min-width: 1401px)") &&
    etapaA.includes("top: var(--header-h); right: 0;"));
  check("Etapa A (4) container query do palco: grade/YT/controles",
    etapaA.includes("#stage-wrap { container-type: inline-size; }") &&
    etapaA.includes("@container (max-width: 580px)") &&
    etapaA.includes("minmax(min(168px, 100%), 1fr)") &&
    etapaA.includes("#yt-body { flex-direction: column; gap: 10px; }") &&
    appA.includes("function syncStageMoreMenu()") &&
    etapaA.includes("#vc-more { display: inline-flex !important; }"));
  // conta do palco em 1101px com os degraus novos (servidores 60 +
  // canais 200 + chat 284, membros sobrepostos): sobra > 500px
  check("Etapa A (4) palco em 1101px passa de ~189 p/ >500px",
    1101 - 60 - 200 - 284 > 500 && 901 - 60 - 190 - 264 > 380);
  // 5: controles do celular
  check("Etapa A (5) controles celular: safe center, mic alcancavel",
    etapaA.includes("justify-content: safe center;") &&
    etapaA.includes("#stage-controls .leave-pill span { display: none; }") &&
    htmlA.includes('id="vs-leave" title="Desconectar da voz" data-tip="Desconectar da voz" aria-label="Desconectar da voz"'));
  // 14: nome sem cargo / cargo / pilula + contraste por matiz
  check("Etapa A (14) sem cargo sem hsl inline; cargo via --role-color",
    !appA.includes("style=\"color:${authorColor}\"") &&
    appA.includes('style="--role-color:${authorColor}"') &&
    appA.includes('style="--role-color:${readableRoleColor(role.color)}"') &&
    etapaA.includes(".plain-name { color: var(--text-strong); }") &&
    etapaA.includes(".tile-foot .role-name {") &&
    etapaA.includes("color-mix(in srgb, var(--role-color, #fff) 28%, #fff)"));
  const hslContrast = (hsl, bgLum) => {
    const m = /hsl\((\d+) (\d+)% (\d+)%\)/.exec(hsl);
    if (!m) return 0;
    const h = +m[1], sat = +m[2] / 100, l = +m[3] / 100;
    const c = (1 - Math.abs(2 * l - 1)) * sat;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const mm = l - c / 2;
    const rgb = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] :
      h < 180 ? [0, c, x] : h < 240 ? [0, x, c] :
      h < 300 ? [x, 0, c] : [c, 0, x];
    const lin = (v) => { const u = v + mm;
      return u <= 0.03928 ? u / 12.92 : Math.pow((u + 0.055) / 1.055, 2.4); };
    const fg = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) +
      0.0722 * lin(rgb[2]);
    return (Math.max(fg, bgLum) + 0.05) / (Math.min(fg, bgLum) + 0.05);
  };
  const hues = ["#f5c86b", "#1d3fae", "#7c3aed", "#23a55a", "#f23f43",
    "#00a8fc", "#eb459e", "#fee75c", "#5865f2", "#57f287"];
  check("Etapa A (14) cor do cargo >= 4,5:1 nos dois temas (10 matizes)",
    hues.every((c) => hslContrast(readableNameColor(c, false), 0.012) >= 4.4) &&
    hues.every((c) => hslContrast(readableNameColor(c, true), 0.88) >= 4.4),
    hues.map((c) => c + ":" +
      hslContrast(readableNameColor(c, true), 0.88).toFixed(2)).join(" "));
  // 15: semanticas pequenas
  check("Etapa A (15) selos/danger com fundo escurecido; accent-text",
    etapaA.includes("--red-strong: color-mix(in srgb, var(--red) 76%, #000);") &&
    etapaA.includes("--green-strong: color-mix(in srgb, var(--green) 72%, #000);") &&
    etapaA.includes("background: var(--red-strong); color: #fff;") &&
    etapaA.includes("--accent-text: var(--accent-hover);") &&
    etapaA.includes("#send-btn { color: var(--accent-text); }"));
  // 16: set-check empilha
  check("Etapa A (16) explicacao do set-check empilha em 100%",
    etapaA.includes(".set-check > .set-sub {") &&
    etapaA.includes("flex: 1 1 100%; min-width: 0;"));
  // 30: desabilitados
  check("Etapa A (30) desabilitado com desenho (anexar/tela/fila)",
    etapaA.includes("#attach-btn:disabled") &&
    etapaA.includes(".queue-item button:disabled") &&
    etapaA.includes("cursor: not-allowed; filter: grayscale(.4);") &&
    appA.includes('btn.setAttribute("aria-disabled", allowed ? "false" : "true");') &&
    appA.includes("is-disabled"));
  // 31: alvos 44
  check("Etapa A (31) alvos 44: tablet, Parar, autocomplete, checkbox",
    etapaA.includes("@media (min-width: 761px) and (max-width: 1100px) and (pointer: coarse)") &&
    etapaA.includes(".tile-foot .watch-btn::before {") &&
    etapaA.includes(".ac-item { min-height: 44px; padding-block: 10px; }") &&
    etapaA.includes(".stage-more-menu input[type=\"checkbox\"]"));
  // 32/33: pilula estreita; tooltip do ⋯ fora
  check("Etapa A (32/33) pilula estreita sem selo; ⋯ sem tooltip cortado",
    etapaA.includes("@container (max-width: 260px)") &&
    etapaA.includes(".tile-foot .role-badge { display: none; }") &&
    !appA.includes('data-tile-menu data-tip="Opções"') &&
    appA.includes('data-tile-menu aria-label="Opções de'));
  // 34: lightbox
  check("Etapa A (34) lightbox: fechar/legenda/foco/safe-area/dialog",
    htmlA.includes('id="lightbox-close"') &&
    htmlA.includes('id="lightbox-caption"') &&
    htmlA.includes('role="dialog" aria-modal="true" aria-label="Imagem ampliada"') &&
    appA.includes("function closeLightbox()") &&
    appA.includes("lightboxReturnFocus") &&
    etapaA.includes("#lightbox-close {") &&
    etapaA.includes("var(--safe-top)"));
  // 35: digitando
  check("Etapa A (35) digitando resume e nao vaza",
    typingLabel([]) === "" &&
    typingLabel(["Ana"]) === "Ana está digitando…" &&
    typingLabel(["Ana", "Bia"]) === "Ana e Bia estão digitando…" &&
    typingLabel(["Ana", "Bia", "Cid"]) ===
      "Ana, Bia e mais 1 pessoa estão digitando…" &&
    typingLabel(["Ana", "Bia", "Cid", "Duda", "Eva"]) ===
      "Ana, Bia e mais 3 pessoas estão digitando…" &&
    etapaA.includes("#typing-bar {") &&
    etapaA.includes("white-space: nowrap; overflow: hidden; text-overflow: ellipsis;"));
  // 36: textos longos
  check("Etapa A (36) textos longos: paineis/autocomplete/slider/envio",
    etapaA.includes("-webkit-line-clamp: 4;") &&
    etapaA.includes(".ac-item small { flex: 1 1 auto; text-align: right; }") &&
    etapaA.includes(".ctx-slider input[type=\"range\"] { flex: 1 1 60px;") &&
    etapaA.includes("#attach-bar .attach-label {") &&
    appA.includes('label.className = "attach-label";'));
  // 37: cabecalho 901-1100 + overlay encostado
  check("Etapa A (37) cabecalho 901-1100 e overlay no --header-h",
    etapaA.includes("@media (min-width: 901px) and (max-width: 1100px)") &&
    etapaA.includes("#chat-header .topic {") &&
    etapaA.includes("--header-h: 52px;"));
  // 65: offline/silenciado
  check("Etapa A (65) offline/silenciado legiveis",
    etapaA.includes(".member.offline { opacity: .72; }") &&
    etapaA.includes(".panel-item.mention-muted-item { opacity: .82; }"));
  // 66: icones monocromaticos, AFK sem duplicar, ⋯ canal no hover
  check("Etapa A (66) sem emoji colorido nos indicadores; AFK 1x",
    !appA.includes("💤🔇") && !appA.includes("👑🔇") &&
    !appA.includes('>💬${state.unreadMentions') &&
    appA.includes('icon("bellOff", "ic-inline")') &&
    appA.includes('icon("msg", "ic-inline")') &&
    etapaA.includes(".channel .chan-menu-btn[data-chan-menu],") &&
    etapaA.includes("@media (hover: hover) and (pointer: fine)"));
  // 67: rotulos
  check("Etapa A (67) campos/botoes com aria-label",
    ["admin-people-search", "admin-new-role-name", "new-channel-name",
     "admin-invite-expires", "admin-log-search", "screen-quality"]
      .every((id) => htmlA.includes(`id="${id}" aria-label="`)) &&
    htmlA.includes('id="btn-mic" title="Mutar microfone" data-tip="Mutar microfone" aria-label="Mutar microfone"') &&
    htmlA.includes('id="yt-close" aria-label="Fechar o YouTube só para você"'));
  // 68: foco/semantica
  check("Etapa A (68) emoji foca, modais dialog, abas, toast aria-live",
    appA.includes("if (btns[0]) btns[0].focus();") &&
    htmlA.includes('role="dialog" aria-modal="true" aria-label="Configurações"') &&
    htmlA.includes('role="tablist" aria-label="Seções do painel"') &&
    htmlA.includes('id="admin-pane-overview" role="tabpanel"') &&
    appA.includes('nav.setAttribute("role", "tablist");') &&
    appA.includes('painel.setAttribute("role", "tabpanel");') &&
    // pos-2.29 (24): aria-live no span do texto + botao fechar
    htmlA.includes('<span id="toast-text" aria-hidden="true"></span><span id="toast-live" class="sr-only" role="status" aria-live="polite" aria-atomic="true"></span>'));
  // 69: safe-area + theme-color
  check("Etapa A (69) safe-area paisagem e theme-color por tema",
    !appA.includes("const THEME_COLORS = {") && appA.includes("--theme-color") &&
    appA.includes('themeMeta.setAttribute("content",') &&
    htmlA.includes("var cores = { onix:") &&
    etapaA.includes("@media (orientation: landscape) and (max-height: 500px)") &&
    etapaA.includes("padding-left: max(var(--composer-inset), var(--safe-left));"));
  // 70: overscroll/flash/zoom/scrollbar
  check("Etapa A (70) overscroll, tap-highlight, zoom iOS, scrollbar chat",
    etapaA.includes("overscroll-behavior: none;") &&
    etapaA.includes("-webkit-tap-highlight-color: transparent;") &&
    etapaA.includes("-webkit-text-size-adjust: 100%;") &&
    etapaA.includes("#messages::-webkit-scrollbar-thumb {"));
  // 71: telas largas
  check("Etapa A (71) telas largas: grade/linhas com teto",
    etapaA.includes("@media (min-width: 1920px)") &&
    etapaA.includes("width: min(100%, 1680px); margin-inline: auto;") &&
    etapaA.includes("calc((100% - 980px) / 2)"));
  // 72: temas/status/logo
  check("Etapa A (72) cartoes iguais, status real, logo circular",
    etapaA.includes(".theme-option { display: flex; min-width: 0; }") &&
    etapaA.includes(".theme-card-foot {\n  margin-top: auto;") &&
    etapaA.includes(".settings-mobile-who small.status-busy") &&
    appA.includes('class="status-${escapeHtml(statusClass)}"') &&
    etapaA.includes(".login-logo, #nick-modal .login-logo { border-radius: 50%; }"));
  // 73: vazios secundarios
  check("Etapa A (73) vazios: fila/mencoes/admin no mesmo padrao",
    appA.includes("<b class=\"empty-state-title\">Fila vazia</b>") &&
    appA.includes("<b class=\"empty-state-title\">Nenhuma menção ainda</b>") &&
    appA.includes('class="set-sub empty-note"') &&
    htmlA.includes("<b class=\"empty-state-title\">Fila vazia</b>") &&
    etapaA.includes(".empty-note {"));
}


// --- Etapa B: comportamento cliente (itens 8-10,13,22-29,74,76-79) ---
{
  const normB = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const appB2 = normB("web/app.js");
  const htmlB = normB("web/index.html");
  const swB = normB("web/sw.js");
  const rsB = normB("src/main.rs");
  // 8: trocar de sala mantém live e não sinaliza fora de voz
  check("Etapa B (8) troca mantem live, sem fora-de-voz, AFK barra live",
    appB2.includes("leaveVoice(false, { switching: true })") &&
    appB2.includes("if (!switching) {\n    notifyAppVoiceState(false);") &&
    appB2.includes("if (!switching) {\n    stopCamera(false);") &&
    appB2.includes("live sobrevive à troca, mas não entra no AFK") &&
    appB2.includes("leaveVoice(false, { switching: !!willRejoin })"));
  // 9: recusa correlacionada por canal+nonce, cliente e servidor
  check("Etapa B (9) recusa velha nao desfaz entrada nova",
    voiceJoinRefusalMatches(
      { code: "voice_join_refused", channel_id: "a", join_id: "1" },
      { channelId: "b", joinId: "2" }) === false &&
    voiceJoinRefusalMatches(
      { code: "voice_join_refused", channel_id: "a", join_id: "1" },
      { channelId: "a", joinId: "2" }) === false &&
    voiceJoinRefusalMatches(
      { code: "voice_join_refused", channel_id: "b", join_id: "2" },
      { channelId: "b", joinId: "2" }) === true &&
    voiceJoinRefusalMatches(
      { code: "voice_join_refused", message: "Sala cheia" },
      { channelId: "b", joinId: "2" }) === true &&
    appB2.includes("join_id: joinId") &&
    (rsB.match(/"join_id": join_id/g) || []).length >= 3 &&
    rsB.includes('"join_id": valid_client_nonce(v, "join_id")'));
  // 10: chamada correlacionada por client_call_id ponta a ponta
  check("Etapa B (10) cancelar+religar nao mistura chamadas",
    dmCallRingingPlan({ client_call_id: "velha", call_id: "c1" },
      { phase: "ringing-out", clientId: "nova", id: null },
      ["velha"]) === "cancel" &&
    dmCallRingingPlan({ client_call_id: "velha", call_id: "c1" },
      { phase: "ringing-out", clientId: "nova", id: null },
      []) === "ignore" &&
    dmCallRingingPlan({ client_call_id: "nova", call_id: "c2" },
      { phase: "ringing-out", clientId: "nova", id: null },
      ["velha"]) === "accept" &&
    appB2.includes("client_call_id: clientId") &&
    appB2.includes('send({ event: "dm_call_cancel", client_call_id: dmCall.clientId })') &&
    rsB.includes("client_call_id: String") &&
    rsB.includes('"client_call_id": call.client_call_id'));
  // 13: settings corrompidas normalizam por inteiro
  const defaultsB = { nick: "", micId: "", speakerId: "", cameraId: "",
    inputVol: 100, outputVol: 100, echo: true, noise: true, agc: true,
    mode: "vad", pttCode: "KeyV", pttLabel: "V", pttDelayMs: 200,
    vadSensitivity: 50, screenQuality: "720p30", userVolumes: {},
    screenVolumes: {}, duckingEnabled: true, duckingIntensity: 50,
    ytVolume: 80, notifications: true, theme: "onix",
    soundsEnabled: true, soundsVolume: 70, muteCode: "", muteLabel: "",
    deafenCode: "", deafenLabel: "", soundboardEnabled: true,
    soundboardVolume: 80, voiceBitrateKbps: 64, voiceStereo: false,
    screenAudioStereo: false, screenAudioBitrateKbps: 192,
    screenPreview: true, fontSize: 15, density: "confortavel",
    reduceMotion: false, collapsedCats: {}, noiseStrong: false,
    gamePresence: false, gameExtra: "" };
  const corrupt = normalizeSettings({
    userVolumes: "quebrado", screenVolumes: [1, 2],
    collapsedCats: "x", outputVol: "abc", inputVol: 9999,
    mode: "grito", pttDelayMs: 999999, vadSensitivity: -5,
    voiceBitrateKbps: 999, fontSize: "grande", density: "x",
    echo: "sim", nick: 42, screenQuality: "4k", lixo: true,
  }, defaultsB);
  const vols = normalizeSettings(
    { userVolumes: { a: 250, b: "x", c: 50 } }, defaultsB);
  check("Etapa B (13) normalizeSettings completa",
    corrupt.outputVol === 100 && corrupt.inputVol === 150 &&
    corrupt.mode === "vad" && corrupt.pttDelayMs === 2000 &&
    corrupt.vadSensitivity === 0 && corrupt.voiceBitrateKbps === 64 &&
    corrupt.fontSize === 15 && corrupt.density === "confortavel" &&
    corrupt.echo === true && corrupt.nick === "" &&
    corrupt.screenQuality === "720p30" && !("lixo" in corrupt) &&
    JSON.stringify(corrupt.userVolumes) === "{}" &&
    JSON.stringify(corrupt.collapsedCats) === "{}" &&
    vols.userVolumes.a === 200 && vols.userVolumes.c === 50 &&
    !("b" in vols.userVolumes) &&
    normalizeSettings(null, defaultsB).mode === "vad" &&
    normalizeSettings("x", defaultsB).outputVol === 100);
  // 2.40.10: opcoes no perfil (PTT/volume nao somem no link novo)
  const payload24010 = profileSettingsPayload(
    { nick: "Rafa", mode: "ptt", pttCode: "F9", soundboardVolume: 35 }, 123);
  check("2.40.10 opcoes do perfil: payload sem apelido + plano welcome",
    payload24010.updated_at === 123 &&
    payload24010.values.mode === "ptt" &&
    payload24010.values.pttCode === "F9" &&
    payload24010.values.soundboardVolume === 35 &&
    !("nick" in payload24010.values) &&
    profileSettingsWelcomePlan(null, 0) === "upload" &&
    profileSettingsWelcomePlan(payload24010, 0) === "apply" &&
    // 2.40.11: carimbo local novo sem pendencia NAO sobrescreve
    // o perfil (sessao com padrao nao apaga o PTT no Mouse 5);
    // pendencia de confirmacao sobe; ack velho nao limpa nova
    profileSettingsWelcomePlan(payload24010, 999) === "apply" &&
    profileSettingsWelcomePlan(payload24010, 0, 555) === "upload" &&
    profileSettingsWelcomePlan(null, 0, 555) === "upload" &&
    settingsAckClearsDirty(555, 555) === true &&
    settingsAckClearsDirty(555, 900) === true &&
    settingsAckClearsDirty(555, 100) === false &&
    settingsAckClearsDirty(0, 900) === false &&
    profileSettingsWelcomePlan({ values: {} }, 0) === "upload");
  check("2.40.10 tela preta assistindo recupera em degraus",
    blackScreenRecoveryPlan({ blackMs: 1000, sinceActionMs: 99999 }) === "none" &&
    blackScreenRecoveryPlan({ blackMs: 7000, sinceActionMs: 99999 }) === "force-request" &&
    blackScreenRecoveryPlan({ blackMs: 7000, sinceActionMs: 1000 }) === "none" &&
    blackScreenRecoveryPlan({ blackMs: 20000, sinceActionMs: 99999 }) === "recreate");
  // 22: push com prazo
  check("Etapa B (22) serviceWorker.ready com prazo",
    appB2.includes("function serviceWorkerReady(timeoutMs = 8000)") &&
    (appB2.match(/await serviceWorkerReady\(\)/g) || []).length === 3 &&
    !appB2.includes("await navigator.serviceWorker.ready"));
  // 23/25: speaking zera e nós de áudio desconectam
  check("Etapa B (23/25) speaking nao prende, analyser nao vaza",
    appB2.includes("disconnectRemoteAnalyser(peer); // Etapa B (23)") &&
    appB2.includes("peer.speaking = false;\n    updateSpeakingUi();") &&
    appB2.includes("if (voice.inputGain) { try { voice.inputGain.disconnect(); }") &&
    appB2.includes("peer.gainNodes = { mic: null, screen: null };"));
  // 24: cargo com hífen/ponto/+ mencionado (cliente e servidor)
  const rolesB = [
    { id: "r1", name: "Mod-Chefe" }, { id: "r2", name: "Mod.Chefe" },
    { id: "r3", name: "Mod+Chefe" }, { id: "r4", name: "Simples" }];
  check("Etapa B (24) cargo com - . + e mencionado",
    detectMassMentionsClient("oi @Mod-Chefe!", rolesB).roleIds.join() === "r1" &&
    detectMassMentionsClient("oi @Mod.Chefe!", rolesB).roleIds.join() === "r2" &&
    detectMassMentionsClient("oi @Mod+Chefe!", rolesB).roleIds.join() === "r3" &&
    detectMassMentionsClient("oi @Simples.", rolesB).roleIds.join() === "r4" &&
    detectMassMentionsClient("oi @Mod-Chefe.", rolesB).roleIds.join() === "r1" &&
    autocompleteContext("@Mod+", 5).kind === "mention" &&
    // pos-2.29 (3): tokenizador novo, mesmos simbolos no token
    // e aparo de pontuacao final progressivo
    rsB.includes("matches!(tc, '_' | '.' | '+' | '-')") &&
    rsB.includes("folded.ends_with(['.', '+', '-'])"));
  // 26: instant não publica texto meio digitado
  check("Etapa B (26) instant nao publica bio/atividade meio digitadas",
    appB2.includes("const newActivity = instant") &&
    appB2.includes("const newBio = instant") &&
    appB2.includes('opts.fromId !== "set-status"'));
  // 27: troca de câmera mantém quadro de quem assiste
  const cls = classifyRemoteVideoStreams(
    [{ id: "cam-velha", alive: true }, { id: "tela", alive: true }],
    { "cam-nova": "camera", tela: "screen" },
    { camId: "cam-velha", screenId: "tela" });
  const clsOff = classifyRemoteVideoStreams(
    [{ id: "cam-velha", alive: true }], {},
    { camId: "cam-velha", screenId: null });
  check("Etapa B (27) replaceTrack nao some com o quadro",
    cls.camId === "cam-velha" && cls.screenId === "tela" &&
    cls.unknownIds.length === 0 && clsOff.camId === null &&
    !appB2.includes("announceStreamsToAll(); // stream novo"));
  // 28: qualidade honesta
  check("Etapa B (28) qualidade de tela honesta/efetiva",
    screenQualityEffective({ width: 1920, height: 1080, fps: 60 },
      { width: 1280, height: 720, frameRate: 30 }).ok === false &&
    screenQualityEffective({ width: 1280, height: 720, fps: 30 },
      { width: 1280, height: 720, frameRate: 30 }).ok === true &&
    screenQualityEffective({ width: 1280, height: 720 }, null).known === false &&
    appB2.includes("mas esta captura entrega"));
  // 29: prompt virou modal; download no desktop
  check("Etapa B (29) sem prompt(), modal proprio, download desktop",
    !/[^.\w]prompt\(/.test(appB2) &&
    appB2.includes("function askText(title, initial") &&
    htmlB.includes('id="ask-modal"') &&
    appB2.includes('a.att-card[download]'));
  // 74: SW focus com fallback; 404/401 não é fora do ar
  check("Etapa B (74) SW notificationclick e navegacao !ok",
    swB.includes("await client.focus();\n      } catch { continue; }") &&
    swB.includes("if (!resp.ok && resp.status >= 500) return offlinePage();"));
  // 76: YouTube geração + script único
  check("Etapa B (76) YT onReady com geracao, retry sem acumular script",
    appB2.includes("if (gen !== yt.playerGen || !yt.player) return;") &&
    appB2.includes("script[data-fst-yt-api]") &&
    appB2.includes("yt.playerGen++; // Etapa B (76)"));
  // 77: chat/render
  check("Etapa B (77) anexo sem mime, render, rascunho, colar, lightbox",
    appB2.includes('const mime = String(a.mime || "");') &&
    appB2.includes("pinnedIds") &&
    appB2.includes("function schedulePersistDrafts()") &&
    appB2.includes("colar imagem+texto não perde o texto") &&
    appB2.includes('img.removeAttribute("src")'));
  // 78: autoplay, fila, mapas, Enter duplo
  check("Etapa B (78) audio retry, fila com teto, poda, Enter duplo",
    appB2.includes("function retryRemoteAudio()") &&
    signalQueuePlan(60, "candidate") === "drop" &&
    signalQueuePlan(59, "candidate") === "queue" &&
    signalQueuePlan(300, "description") === "drop" &&
    appB2.includes("pruneMapToSize(state.historyWarned, 100)") &&
    enterAttemptAllowed(null, 1000) === true &&
    enterAttemptAllowed({ at: 1000 }, 5000) === false &&
    enterAttemptAllowed({ at: 1000 }, 11000) === true &&
    // 2.40.8: clique em Entrar nunca mudo (hello ja mandado
    // nao bloqueia; conectando espera avisando; sem socket
    // conecta; autenticado nao remanda)
    enterClickPlan(1, false) === "hello" &&
    enterClickPlan(0, false) === "wait" &&
    enterClickPlan(null, false) === "connect" &&
    enterClickPlan(2, false) === "connect" &&
    enterClickPlan(3, false) === "connect" &&
    enterClickPlan(1, true) === "none");
  // 79: lógica pura
  check("Etapa B (79) NaN, jogo com =, link com parenteses, bytes",
    classifyQuality(NaN, NaN) === null &&
    classifyQuality(NaN, 0) === "good" &&
    classifyQuality(Infinity, null) === null &&
    duckingStepFactor(NaN, 0.5) === 0.5 &&
    Number.isFinite(duckingStepFactor(0.5, NaN)) &&
    parseExtraGames("Jogo=Legal=meu-jogo.exe")[0].name === "Jogo=Legal" &&
    trimUrlTail("https://pt.wikipedia.org/wiki/X_(desambiguacao)").url
      .endsWith("_(desambiguacao)") &&
    trimUrlTail("https://exemplo.com/a).").tail === ")." &&
    formatContent("veja https://exemplo.com/X_(a) fim")
      .includes('href="https://exemplo.com/X_(a)"') &&
    formatBytes(1024 * 1024 * 1024) === "1,0 GB" &&
    formatBytes(NaN) === "0 B" && formatBytes(-5) === "0 B");
}

// --- Etapa D (desktop/scripts/infra: 6,7,11,12,29,56-64,75) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const desk = norm("desktop/src-tauri/src/main.rs");
  const deskJs = norm("desktop/src/main.js");
  const capDef = norm("desktop/src-tauri/capabilities/default.json");
  const conf = norm("desktop/src-tauri/tauri.conf.json");
  const linkBat = norm("INICIAR-COM-LINK.bat");
  const iniciarBat = norm("INICIAR.bat");
  const pubBat = norm("PUBLICAR-ATUALIZACAO.bat");
  const prepBat = norm("PREPARAR-GITHUB.bat");
  // findstr nao tem alternancia/grupo: padrao antigo recusava ate
  // 2.21.0; bat so digitos/pontos, zero a esquerda e do .mjs
  check("publicar versao: findstr simples aceita 2.21.0, sem alternancia",
    pubBat.includes('findstr /R "^[0-9][0-9]*\\.[0-9][0-9]*\\.[0-9][0-9]*$"') &&
    !pubBat.includes("\\|") &&
    pubBat.includes('set "VERSAO=!VERSAO: =!"'));
  const linkSh = norm("iniciar-com-link.sh");
  const iniciarSh = norm("iniciar.sh");
  const cloudSh = norm("instalar-na-nuvem.sh");
  const dockerfile = norm("Dockerfile");
  const compose = norm("docker-compose.yml");
  const caddy = norm("Caddyfile");
  const dockerignore = norm(".dockerignore");
  const workflow = norm(".github/workflows/publicar-app.yml");
  const mainRs = norm("src/main.rs");

  // 6: comando da pagina so do servidor salvo + rate limit + validacao
  check("Etapa D (6) desktop confere pagina x servidor salvo + rate limit",
    desk.includes("fn pagina_do_servidor_salvo") &&
    desk.includes("fn somente_tela_local") &&
    desk.includes("fn comando_rate_ok") &&
    (desk.match(/pagina_do_servidor_salvo\(&app, &window, &request\)/g) || []).length >= 5 &&
    desk.includes("fn atalho_acelerador_valido") &&
    desk.includes("fn ptt_mouse_valido") &&
    !capDef.includes("allow-set-global-shortcuts") &&
    !capDef.includes("allow-avisar-bandeja"));
  // 11: ngrok salvo morto procura link atual
  check("Etapa D (11) ngrok salvo entra na busca do link atual",
    deskJs.includes('".ngrok-free.app"') &&
    deskJs.includes("host.endsWith(sufixo)") &&
    desk.includes("fn eh_host_tunel("));
  // 12: fechar principal sem bandeja encerra mesmo com config aberta
  check("Etapa D (12) fechar sem bandeja encerra; show_main recria",
    desk.includes("confirmar_descartar_config") &&
    desk.includes('get_webview_window("config")') &&
    desk.includes("window.app_handle().exit(0)") &&
    desk.includes("fn criar_janela_principal") &&
    desk.includes("não consegui recriar a janela principal"));
  // 29: handlers download/nova janela/navegacao na janela principal
  check("Etapa D (29) on_download/on_new_window/on_navigation + externo",
    desk.includes(".on_navigation(") && desk.includes(".on_new_window(") &&
    desk.includes(".on_download(") && desk.includes("fn abrir_externo") &&
    desk.includes("fn nome_download_seguro") &&
    desk.includes("NewWindowResponse::Deny") &&
    JSON.parse(conf).app.windows.length === 0);
  // 56: PID exato, link velho limpo, push sem commit alheio
  check("Etapa D (56) PID pela porta/caminho, link limpo, push guardado",
    linkBat.includes("Get-NetTCPConnection -LocalPort %PORTA%") &&
    !linkBat.includes("Get-Process fst") &&
    !linkBat.includes("Get-Process cloudflared") &&
    linkBat.includes("PUBLICAR-LINK.ps1") &&
    linkSh.includes("publicar_link") &&
    linkSh.includes("commit-tree") &&
    linkSh.includes("update-index --add"));
  // 57: senha dono oculta, sem fallback fraco
  check("Etapa D (57) senha dono oculta e sem %RANDOM%/$RANDOM",
    linkBat.includes("-AsSecureString") && !linkBat.includes("%RANDOM%") &&
    linkSh.includes("read -rsp") && !linkSh.includes("sorteio=($RANDOM") &&
    iniciarBat.includes("-AsSecureString"));
  // 58: publicar/preparar com travas e erro por passo
  check("Etapa D (58) branch/remote/versao crescente/travas/erros",
    pubBat.includes("conferir-publicacao") &&
    pubBat.includes("validar-updater") &&
    !pubBat.includes("git add -A") &&
    !prepBat.includes("git add -A") &&
    prepBat.includes("preparar-github") &&
    prepBat.includes("adicionar-publicaveis"));
  // 59: cloud sem curl|sh, firewall persistente, healthcheck, relay
  check("Etapa D (59) cloud apt assinado/persistente/healthcheck/relay",
    !cloudSh.includes("get.docker.com | sudo sh") &&
    cloudSh.includes("download.docker.com/linux/ubuntu") &&
    cloudSh.includes("persistir_regras_fst") && cloudSh.includes("ip6tables") &&
    cloudSh.includes("/api/health") &&
    cloudSh.includes("49152-65535/udp"));
  // 60/63: imagens pinadas, --locked, healthcheck/limites, coturn, ignore
  check("Etapa D (60/63) pinos/limites/coturn/dockerignore",
    dockerfile.includes("rust:1.100.1-slim") &&
    dockerfile.includes("cargo build --release --locked") &&
    dockerfile.includes("HEALTHCHECK") &&
    compose.includes("image: caddy:2.11.9") &&
    compose.includes("image: coturn/coturn:4.19.2-r0") &&
    compose.includes("--external-ip=") &&
    compose.includes("--denied-peer-ip=192.168.0.0-192.168.255.255") &&
    compose.includes("--user-quota=") &&
    compose.includes("mem_limit:") && compose.includes("healthcheck:") &&
    compose.includes("FST_ALLOWED_HOSTS:") &&
    dockerfile.includes("@sha256:") &&
    compose.includes("caddy:2.11.9@sha256:") &&
    compose.includes("coturn/coturn:4.19.2-r0@sha256:") &&
    dockerignore.startsWith("#") && dockerignore.includes("\n*\n") &&
    dockerignore.includes("!src/main.rs"));
  // 61: Caddyfile atual + client_ip sem Cf forjavel no trust_proxy
  check("Etapa D (61) client_ip trust_proxy so XFF; Caddy apaga Cf",
    mainRs.includes("Cf-Connecting-Ip é IGNORADO") &&
    caddy.includes("header_up -Cf-Connecting-Ip") &&
    caddy.includes("FST_TRUST_PROXY=1") &&
    !caddy.includes("NAO tem"));
  // 62: workflow CI fora de release, write so no publicar, tag x versao
  check("Etapa D (62) workflow testes read-only + release write + pinos",
    workflow.includes("pull_request:") &&
    workflow.includes("toolchain: ${{ steps.toolchain.outputs.versao }}") &&
    workflow.includes("Toolchain do rust-toolchain.toml (fonte unica)") &&
    workflow.includes("runs-on: windows-2022") &&
    workflow.includes("Tag v$tag nao bate") &&
    (workflow.match(/contents: write/g) || []).length === 2 &&
    workflow.includes("cargo test --locked"));
  // 2.22.3: compose-up fora do CI (kit nuvem opcional nao bloqueia
  // publicar o app); validacoes de config/build/Caddy ficam
  check("2.22.3 CI sem compose up; coturn tmpfs p/ pid",
    !workflow.includes("docker compose up") &&
    !workflow.includes("docker compose pull coturn") &&
    workflow.includes("docker compose config") &&
    workflow.includes("caddy validate") &&
    compose.includes("- /var/tmp") && compose.includes("- /run"));
  // 64: scripts locais porta/senha/confirmacao/re-hash
  check("Etapa D (64) INICIAR porta/senha/health; re-hash cloudflared",
    iniciarBat.includes("%FST_PORT%/api/health") &&
    !iniciarBat.includes("localhost:3000") &&
    iniciarSh.includes("/api/health") &&
    linkSh.includes("hash confere a cada uso") || linkSh.includes("confere a cada uso") || linkSh.includes("sha256") &&
    linkBat.includes("SHA-256 ok"));
  // 75: menores desktop
  // Pos-2.35.2 item 14: minimo da config virou adaptado a work
  // area (tamanho_minimo_adaptado(420,520,...) + variaveis), o
  // literal .min_inner_size(420.0, 520.0) nao existe mais.
  check("Etapa D (75) update throttle/log/autostart/url/janela config",
    desk.includes("ULTIMA_VERIFICACAO_AUTO") &&
    desk.includes("sem log por evento") &&
    desk.includes("entrada orfa") &&
    desk.includes("fn validar_server_url") &&
    desk.includes("tamanho_minimo_adaptado(\n        420.0, 520.0") &&
    desk.includes(".min_inner_size(cfg_min_w, cfg_min_h)") &&
    desk.includes(".resizable(true)"));

  // Auditoria pos-2.19.2 desktop/scripts/infra (4-15, 36-54, 83-87)
  const pubMjs = norm("PUBLICAR-VERSAO.mjs");
  const linkPs1 = norm("PUBLICAR-LINK.ps1");
  const gitattrs = norm(".gitattributes");
  const gitign = norm(".gitignore");
  const capRemote = fs.existsSync(path.join(dir,
    "desktop/src-tauri/capabilities/remote-fst.json"))
    ? norm("desktop/src-tauri/capabilities/remote-fst.json") : "";
  const compilarBat = norm("desktop/COMPILAR-APP.bat");
  const deskReadme = norm("desktop/README.md");
  check("pos-2.19.2 (4/5) updater placeholder barrado; preparar valida",
    pubMjs.includes("minisign public key") &&
    pubMjs.includes("validar-updater") &&
    pubMjs.includes("preparar-github") &&
    workflow.includes("validar-updater") &&
    workflow.indexOf("validar-updater") < workflow.indexOf("npm run build"));
  check("pos-2.19.2 (6/37) capability origem salva; local enxuta",
    desk.includes("add_capability") &&
    desk.includes("CapabilityBuilder::new") &&
    desk.includes("fn url_local_do_app(") &&
    !capDef.includes("core:default") &&
    !capDef.includes("updater:default") &&
    (capRemote === "" ||
      capRemote.includes('"identifier": "remote-fst"')) &&
    desk.includes("registrar_capability_servidor"));
  check("pos-2.19.2 (7) allowlist + conteudo suspeito, sem git add -A",
    pubMjs.includes("PUBLICAVEIS") &&
    pubMjs.includes("adicionar-publicaveis") &&
    !pubMjs.includes('"add", "-A"') &&
    gitign.includes("id_rsa*") && gitign.includes("*.p12") &&
    gitign.includes(".npmrc") && gitign.includes("coturn.conf"));
  check("2.20.0 allowlist ignora LEIA-ME*.txt e LIMPAR-LIGAR (nao publica, nao trava)",
    pubMjs.includes("IGNORADOS_PADROES") &&
    pubMjs.includes("/^LEIA-ME[^/]*\\.txt$/i") &&
    pubMjs.includes("LIMPAR-LIGAR-DO-GITHUB") &&
    pubMjs.includes('"rm", "-r", "--cached"') &&
    pubMjs.includes("!publicavel(rel) && !ignorado(rel)") &&
    gitign.includes("LEIA-ME*.txt") &&
    gitign.includes("LIMPAR-LIGAR-DO-GITHUB.bat"));
  check("pos-2.19.2 (8/9/46) link isolado + vigia + limpeza",
    linkPs1.includes("commit-tree") &&
    linkPs1.includes("update-index") &&
    linkPs1.includes("vigia") &&
    linkBat.includes("PUBLICAR-LINK.ps1") &&
    linkSh.includes("commit-tree") &&
    linkSh.includes("trap"));
  check("pos-2.19.2 (10) cloudflared hash a cada uso, sem marcador",
    !linkSh.includes(".verificado") &&
    linkSh.includes("sha256") &&
    linkBat.includes("Get-FileHash"));
  check("pos-2.19.2 (11/87) CI completo, tag estrita, concorrencia",
    workflow.includes("cargo test --locked") &&
    workflow.includes("--bundles nsis") &&
    workflow.includes("docker compose config") &&
    workflow.includes("docker build") &&
    workflow.includes("shellcheck") &&
    workflow.includes('v[0-9]+.[0-9]+.[0-9]+') &&
    workflow.includes("concurrency:"));
  check("pos-2.19.2 (12/13) release draft->latest, segredo isolado",
    workflow.includes("--draft") &&
    workflow.includes("--draft=false --latest") &&
    workflow.includes("latest-json") &&
    (workflow.match(/TAURI_SIGNING_PRIVATE_KEY:/g) || []).length === 1 &&
    workflow.indexOf("TAURI_SIGNING_PRIVATE_KEY:") >
      workflow.indexOf("assinar-e-publicar:"));
  check("pos-2.19.2 (14/15/47) dono!=servidor, senha forte, porta",
    linkBat.includes("nao pode ser igual") &&
    linkSh.includes("nao pode ser igual") &&
    iniciarBat.includes("nao pode ser igual") &&
    linkSh.includes("gerar_senha") &&
    linkBat.includes("FST_PORT"));
  check("pos-2.19.2 (36/38/39/44/45/86) desktop detalhes",
    desk.includes("fn extensao_perigosa(") &&
    desk.includes("externo") &&
    desk.includes("XBUTTON") || desk.includes("xbutton") ||
    desk.includes("Mouse5"));
  check("pos-2.19.2 (40/41/42/43) tela local host/timeout/save/prova",
    deskJs.includes("host.endsWith(sufixo)") &&
    deskJs.includes("fetchTextoComTimeout") &&
    deskJs.includes("camposMexidos") &&
    deskJs.includes("excluirServidor") &&
    desk.includes("api/health"));
  check("pos-2.19.2 (48) bat/cmd/ps1 CRLF no checkout",
    gitattrs.includes("*.bat text eol=crlf") &&
    gitattrs.includes("*.ps1 text eol=crlf") &&
    gitattrs.includes("*.sh text eol=lf"));
  check("pos-2.19.2 (49/50) publicar retoma; reparo estrutura/fsync",
    pubMjs.includes("--atomic") &&
    pubMjs.includes("fsync") &&
    pubMjs.includes("randomBytes") &&
    pubMjs.includes("conferir-publicacao"));
  check("pos-2.19.2 (51/53/54) nuvem https externo, coturn, caddy",
    cloudSh.includes("Conferindo o HTTPS (https://$DOMAIN/api/health)") &&
    cloudSh.includes("hairpin da nuvem") &&
    cloudSh.includes("validar_env_existente") &&
    cloudSh.includes("gerar_coturn_conf") &&
    compose.includes("coturn.conf:/etc/coturn/turnserver.conf:ro") &&
    !compose.includes("--static-auth-secret=") &&
    caddy.includes("max_size 12MB") &&
    caddy.includes("read_header 10s"));
  check("pos-2.19.2 (83/84/85) NSIS unico, toolchain, npm ci",
    // 2.38.0 item 26: targets EXATO ["nsis"] (extra recusado)
    pubMjs.includes('JSON.stringify(["nsis"])') &&
    norm("rust-toolchain.toml").includes("1.100.1") &&
    norm(".nvmrc").trim() === "20" &&
    compilarBat.includes("npm ci") &&
    !compilarBat.includes("npm install") &&
    deskReadme.includes("npm ci") &&
    deskReadme.includes("desinstalar o MSI"));
}

// --- Etapa E final (2.19.0): irmaos/regressoes A-D ---
{
  const normE = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const deskE = normE("desktop/src-tauri/src/main.rs");
  const pubE = normE("PUBLICAR-ATUALIZACAO.bat");
  const compE = normE("desktop/COMPILAR-APP.bat");
  const srvE = normE("src/main.rs");
  // conf antigo declara "main": setup reusa em vez de derrubar o app;
  // PUBLICAR/COMPILAR migram windows=[] sem tocar na chave do updater
  check("Etapa E conf antigo nao derruba app; bats migram windows",
    deskE.includes('get_webview_window("main").is_some()') &&
    deskE.includes("tauri.conf antigo") &&
    pubE.includes("PUBLICAR-VERSAO.ps1") &&
    compE.includes("PUBLICAR-VERSAO.ps1") &&
    !pubE.includes("[.*?]") && !compE.includes("[.*?]") &&
    normE("PUBLICAR-VERSAO.ps1").includes("PUBLICAR-VERSAO.mjs") &&
    normE("PUBLICAR-VERSAO.mjs").includes("repairTauriConf") &&
    normE("PUBLICAR-VERSAO.mjs").includes("JSON.parse") &&
    !normE("PUBLICAR-VERSAO.ps1").includes("ConvertFrom-Json") &&
    JSON.parse(normE("desktop/src-tauri/tauri.conf.json")).app.windows.length === 0);
  // versoes ALINHADAS entre si em tudo que o CI confere (+ locks);
  // nunca numero fixo: o script de publicar grava a versao nova
  // antes do push, e exigir "2.19.0" aqui derrubava o CI da 2.19.1+
  const vE = (f, re) => (normE(f).match(re) || [])[1];
  const versaoE = JSON.parse(normE("desktop/src-tauri/tauri.conf.json")).version;
  check("Etapa E versoes alinhadas entre si (conf/pkg/cargos/locks)",
    /^\d+\.\d+\.\d+$/.test(versaoE) &&
    JSON.parse(normE("desktop/package.json")).version === versaoE &&
    vE("Cargo.toml", /^version = "(.+)"/m) === versaoE &&
    vE("desktop/src-tauri/Cargo.toml", /^version = "(.+)"/m) === versaoE &&
    vE("Cargo.lock", /name = "fst"\nversion = "(.+)"/) === versaoE &&
    vE("desktop/src-tauri/Cargo.lock", /name = "fst-desktop"\nversion = "(.+)"/) === versaoE &&
    (normE("desktop/package-lock.json").match(new RegExp(`"version": "${versaoE.replace(/\./g, "\\.")}"`, "g")) || []).length >= 2 &&
    normE("PUBLICAR-VERSAO.mjs").includes("package-lock.json") &&
    // package-lock tem chave vazia packages."": ConvertFrom-Json
    // sem -AsHashtable recusa o JSON (derrubou a tag v2.24.0)
    normE(".github/workflows/publicar-app.yml")
      .includes("package-lock.json | ConvertFrom-Json -AsHashtable"));
  // campo morto do automod por sessao removido (flood e por identidade)
  check("Etapa E sem automod_msgs morto no servidor",
    !srvE.includes("automod_msgs"));
}


// --- auditoria pos-2.19.2: cliente web (16, 29-35, 55-68) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const appC = norm("web/app.js");
  const htmlC = norm("web/index.html");
  const cssC = norm("web/style.css");
  const swC = norm("web/sw.js");

  // 16: Safari antigo (undefined+callback), excecao e rejeicao
  // nunca travam nem rejeitam; login nao espera a permissao
  const permCb = await requestNotificationPermissionSafe({
    permission: "default",
    requestPermission(cb) { cb("granted"); return undefined; },
  });
  const permThrow = await requestNotificationPermissionSafe({
    permission: "default",
    requestPermission() { throw new Error("velho"); },
  });
  const permReject = await requestNotificationPermissionSafe({
    permission: "default",
    requestPermission: () => Promise.reject(new Error("nao")),
  });
  const permPreset = await requestNotificationPermissionSafe({
    permission: "denied",
    requestPermission() { throw new Error("nem chama"); },
  });
  check("16 permissao: callback/throw/reject/preset sem travar",
    permCb === "granted" && permThrow === null &&
    permReject === null && permPreset === "denied" &&
    !appC.includes("Notification.requestPermission().catch") &&
    appC.includes("void requestNotificationPermissionSafe"));

  // 34: esquema de anexo/avatar
  check("34 safeMediaUrl: so relativo/http/https/blob/data-imagem",
    safeMediaUrl("/uploads/a.png", "image") === "/uploads/a.png" &&
    safeMediaUrl("logo.png", "image") === "logo.png" &&
    safeMediaUrl("https://x.test/a.pdf", "file").startsWith("https:") &&
    safeMediaUrl("blob:https://x/1", "image").startsWith("blob:") &&
    safeMediaUrl("data:image/png;base64,iVBORw==", "image") !== "" &&
    safeMediaUrl("javascript:alert(1)", "file") === "" &&
    safeMediaUrl(" JaVaScRiPt:alert(1)", "image") === "" &&
    safeMediaUrl("data:text/html;base64,PHNjcmlwdD4=", "file") === "" &&
    safeMediaUrl("data:image/svg+xml;base64,PHN2Zz4=", "image") === "" &&
    safeMediaUrl("//evil.test/a.png", "image") === "" &&
    safeMediaUrl("vbscript:x", "file") === "" &&
    safeMediaUrl("", "image") === "" &&
    appC.includes("safeMediaUrl(a.url"));

  // 30: tela cheia
  check("30 fullscreenPlan: request/webkit/video/sair/sem suporte",
    fullscreenPlan({ hasRequest: true }) === "request" &&
    fullscreenPlan({ hasWebkitRequest: true }) === "webkit" &&
    fullscreenPlan({ hasVideoEnter: true }) === "video" &&
    fullscreenPlan({ isFullscreen: true, hasExit: true }) === "exit" &&
    fullscreenPlan({}) === "unsupported" &&
    appC.includes("Tela cheia não disponível"));

  // 31: tetos memoria/DOM + janela
  const many = Array.from({ length: 900 }, (_, i) =>
    ({ id: "m" + i, timestamp: i }));
  const trimmed = trimMessageList(many, MESSAGE_MEMORY_MAX, ["m0"]);
  const win0 = messageWindowPlan(500, 0, 0, "initial");
  const winOlder = messageWindowPlan(500, win0.start, win0.shown, "older");
  const winAround = messageWindowPlan(500, 0, 0, { around: 10 });
  check("31 teto memoria 500 (keepId preserva) e janela DOM <=300",
    MESSAGE_MEMORY_MAX === 500 && MESSAGE_DOM_MAX === 300 &&
    trimmed.length === 501 && trimmed[0].id === "m0" &&
    trimmed[trimmed.length - 1].id === "m899" &&
    win0.shown === MESSAGE_DOM_INITIAL && win0.end === 500 &&
    win0.hiddenOlder === 300 &&
    winOlder.start === 200 && winOlder.shown === 300 &&
    winAround.start === 0 && winAround.shown === 300 &&
    mergeHistory(many, []).length === 500 &&
    appC.includes("revealOlderMessages") &&
    appC.includes("msg-older-btn"));

  // 32: roving de verdade (descendentes fora do Tab)
  check("32 roving: descendentes sempre -1, setas dentro da mensagem",
    appC.includes('<button tabindex="-1" class="reaction') &&
    appC.includes('data-reply-target="${escapeHtml(m.reply_to.id)}" tabindex="-1"') &&
    appC.includes('loading="lazy" tabindex="-1" role="button" aria-label="Ampliar imagem') &&
    appC.includes('a[href], [data-spoiler]') &&
    appC.includes("syncMessageRovingTabindex(msg)"));

  // 33: stats singleton
  const gate = createStatsGate();
  const g1 = gate.tryBegin();
  check("33 statsGate: um ciclo por vez, geracao invalida",
    g1 > 0 && gate.tryBegin() === 0 && gate.isCurrent(g1) &&
    (gate.end(g1), gate.tryBegin() > g1) &&
    (gate.cancel(), !gate.running) &&
    appC.includes("statsGate.tryBegin()"));

  // 35: fila de anexo subido
  const flush = attachmentFlushPlan([
    { id: "a", state: "queued" }, { id: "b", state: "uncertain" },
    { id: "c", state: "sent" },
  ], true);
  check("35 anexo: queued reenvia sozinho, uncertain pede confirmacao",
    flush.send.join() === "a" && flush.prompt.join() === "b" &&
    attachmentFlushPlan([{ id: "a", state: "queued" }], false)
      .send.length === 0 &&
    appC.includes("flushQueuedAttachmentSends(); // 35") &&
    appC.includes("Reenviar anexo") &&
    appC.includes('e.state = "uncertain"'));

  // 29/58/61/66 puros
  check("29 foco pos-upload so sem modal e compositor visivel",
    uploadFocusPlan({ modalOpen: false, composerVisible: true }) &&
    !uploadFocusPlan({ modalOpen: true, composerVisible: true }) &&
    !uploadFocusPlan({ modalOpen: false, composerVisible: false }));
  check("58 editar vazio avisa (nao cancela em silencio)",
    editSavePlan("", "oi") === "empty" &&
    editSavePlan("  ", "oi") === "empty" &&
    editSavePlan("oi", "oi") === "unchanged" &&
    editSavePlan("ola", "oi") === "save" &&
    appC.includes("A edição ficou vazia"));
  check("61 toast pausa em aba oculta",
    toastExpiryPlan(true, 3000).action === "pause" &&
    toastExpiryPlan(false, 3000).action === "run" &&
    appC.includes("toastRemainingMs"));
  check("66 speakingRms puro + buffer reusado",
    speakingRms(new Uint8Array([128, 128])) === 0 &&
    speakingRms(new Uint8Array([255])) > 0.99 &&
    speakingRms(null) === 0 &&
    appC.includes("peer.analyserData") &&
    !appC.includes("const data = new Uint8Array(peer.analyser.fftSize)"));

  // 55/56/57/59/60/64 textos e fiacao
  check("55/64 textos: perfil com botao, sem Configuracoes->Conta",
    htmlC.includes("apelido, perfil e código pessoal usam os botões próprios") &&
    !htmlC.includes("Configurações → Conta") &&
    htmlC.includes("Configurações → Meu perfil"));
  check("56 atalho: mouse so no PTT nos rotulos",
    shortcutButtonLabel("ptt", "V").includes("botão do mouse") &&
    shortcutButtonLabel("mute", "").includes("mouse só no apertar") &&
    shortcutCaptureLabel("deafen").includes("tecla do teclado") &&
    !htmlC.includes("Tecla do teclado ou Mouse 2/3/4/5"));
  check("57 accept igual a tabela de validacao",
    UPLOAD_ACCEPT ===
      Object.keys(UPLOAD_TYPES).map((e) => "." + e).join(",") &&
    !htmlC.includes("image/*") &&
    htmlC.includes('accept=".png,.jpg,.jpeg,.gif,.webp,.pdf,.zip,.txt,.mp3,.mp4"') &&
    AVATAR_ACCEPT === ".png,.jpg,.jpeg,.webp");
  check("59 drop: conversa inteira, modal bloqueia, sem navegar",
    fileDropPlan(["Files"], true, true) === "block" &&
    fileDropPlan(["Files"], true, false) === "allow-chat" &&
    appC.includes('const dropZone = $("main")'));
  check("60 Esc cancela edicao/resposta de qualquer foco",
    appC.includes("openEditor.cancel()") &&
    appC.includes("if (replyingTo) { clearReply(true); return; }"));

  // 62/63: offline sem logo externa; tema pre-pintura + hash CSP
  const inlineScript = (htmlC.match(/<script>([\s\S]*?)<\/script>/) || [])[1] || "";
  const hash = createHash("sha256").update(inlineScript).digest("base64");
  check("62 offline sem imagem externa; 63 hash CSP do tema confere",
    !swC.includes('<img src="/logo.png"') &&
    swC.includes('class="logo"') &&
    inlineScript.includes("fst-settings-v2") &&
    norm("src/main.rs").includes("sha256-" + hash) &&
    cssC.includes("color-scheme: light") &&
    cssC.includes("color-scheme: dark"));

  // 65: fallbacks CSS
  check("65 CSS: vh antes de dvh, color-mix com base, :has com plano B",
    cssC.includes("height: 100vh; height: 100dvh") &&
    /background: var\(--modal-bg\);\n\s*background: color-mix/.test(cssC) &&
    cssC.includes("@supports not selector(:has(*))") &&
    cssC.includes("top: 0; right: 0; bottom: 0; left: 0; inset: 0;"));

  // 67: codigo morto fora (definicao e teste)
  check("67 sem funcoes mortas testadas no cliente",
    !appC.includes("function dmKey(") &&
    !appC.includes("function headerIconButtonsFit(") &&
    !appC.includes("function validClientMsgId("));

  // 68: aria-controls/labelledby apontam p/ ids existentes
  const ids = new Set([...htmlC.matchAll(/ id="([^"]+)"/g)]
    .map((m) => m[1]));
  const ariaRefs = [...htmlC.matchAll(
    /aria-(?:controls|labelledby|describedby)="([^"]+)"/g)]
    .flatMap((m) => m[1].split(/\s+/));
  check("68 aria-controls/labelledby/describedby resolvem",
    ariaRefs.every((id) => ids.has(id)),
    ariaRefs.filter((id) => !ids.has(id)).join(","));
}


// --- auditoria pos-2.20.0: desktop/scripts/infra (2-5,27-53,78-81) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const desk = norm("desktop/src-tauri/src/main.rs");
  const pubMjs = norm("PUBLICAR-VERSAO.mjs");
  const linkSh = norm("iniciar-com-link.sh");
  const iniciarSh = norm("iniciar.sh");
  const cloudSh = norm("instalar-na-nuvem.sh");
  const linkBat = norm("INICIAR-COM-LINK.bat");
  const iniciarBat = norm("INICIAR.bat");
  const compilarBat = norm("desktop/COMPILAR-APP.bat");
  const prepararBat = norm("PREPARAR-GITHUB.bat");
  const linkPs1 = norm("PUBLICAR-LINK.ps1");
  const workflow = norm(".github/workflows/publicar-app.yml");
  const compose = norm("docker-compose.yml");
  const caddy = norm("Caddyfile");
  const dockerfile = norm("Dockerfile");

  // 2: baixa sem instalar; em voz instala so ao sair
  check("pos-2.20 (2) updater baixa separado e instala ao sair da voz",
    desk.includes("INSTALACAO_PENDENTE") &&
    // pos-2.29 (27): download separado, mas com progresso
    // logado e teto de bytes (callback nao e mais vazio)
    desk.includes("update_download.download(") &&
    desk.includes("tarefa_download.abort()") &&
    desk.includes("updater_teto_estourado(") &&
    desk.includes("UPDATER_TETO_BYTES") &&
    desk.includes("updater: baixando {pct}%") &&
    desk.includes("bytes.len() as u64 > UPDATER_TETO_BYTES") &&
    !desk.includes("download_and_install") &&
    desk.includes("fn instalar_pendente") &&
    desk.includes("instalação adiada até sair da voz"));
  // 3: cada commit origin..HEAD varrido (arvore + mensagem)
  check("pos-2.20 (3) guardas varrem cada commit local",
    pubMjs.includes('git(["rev-list", faixa]') &&
    pubMjs.includes('["ls-tree", "-r", "-l", "-z", commit]') &&
    pubMjs.includes('["cat-file", "-p", oid]') &&
    pubMjs.includes("blobsVistos") &&
    !pubMjs.includes('"diff", "--unified=0", "origin/main..HEAD"'));
  // integracao 2.21.0: guardas nao podem barrar a propria arvore
  // (${FST_SENHA:-} dos .sh e TURN dummy de zeros do CI), mas
  // segredo de verdade continua barrado.
  {
    const ini = pubMjs.indexOf("const SENHAS_DE_EXEMPLO");
    const fim = pubMjs.indexOf("function ler(rel)", ini);
    const conteudoSuspeito = new Function(
      pubMjs.slice(ini, fim) + "\nreturn conteudoSuspeito;")();
    const buf = (s) => Buffer.from(s, "utf8");
    check("pos-2.20 (3) guardas sem falso positivo na arvore, segredo barra",
      conteudoSuspeito("iniciar.sh", buf('if [ -z "${FST_SENHA:-}" ]; then')) === null &&
      conteudoSuspeito("iniciar.sh", buf('FST_SENHA="$senha_tmp"')) === null &&
      conteudoSuspeito(".github/workflows/publicar-app.yml",
        buf('TURN_PASS: "' + "0".repeat(64) + '"')) === null &&
      conteudoSuspeito("x.sh", buf("FST_SENHA=abc12345")) !== null &&
      conteudoSuspeito("x.sh", buf('echo "${FST_SENHA:-abc12345}"')) !== null &&
      conteudoSuspeito("x.yml",
        buf('TURN_PASS: "' + "a1".repeat(32) + '"')) !== null &&
      conteudoSuspeito("iniciar.sh", buf(iniciarSh)) === null &&
      conteudoSuspeito("iniciar-com-link.sh", buf(linkSh)) === null &&
      conteudoSuspeito(".github/workflows/publicar-app.yml",
        buf(workflow)) === null);
    // Assinatura minisign (publica) nao e chave secreta: o
    // comentario dela nao pode barrar a publicacao (2.22.0),
    // mas cabecalho/blob de chave secreta de verdade barra,
    // inclusive junto de assinatura. Literais montados por
    // concatenacao pra este arquivo nao se auto-barrar.
    const segredo = "minisign " + "secret key";
    const segredoCifrado = "minisign encrypted " + "secret key";
    const assinatura = "untrusted comment: signature from " + segredo +
      "\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF\n";
    check("guardas: assinatura minisign publica passa, chave secreta barra",
      conteudoSuspeito("testes-logica.mjs", buf(assinatura)) === null &&
      conteudoSuspeito("x.sig",
        buf(Buffer.from(assinatura).toString("base64"))) === null &&
      conteudoSuspeito("updater.key",
        buf("untrusted comment: " + segredoCifrado + "\nRWRTYQ==\n")) !== null &&
      conteudoSuspeito("updater.key",
        buf(Buffer.from("untrusted comment: " + segredoCifrado +
          "\n" + "RWRTYQ==".repeat(30) + "\n").toString("base64"))) !== null &&
      conteudoSuspeito("x.txt",
        buf(assinatura + "untrusted comment: " + segredo + "\n")) !== null &&
      conteudoSuspeito("testes-logica.mjs",
        buf(norm("testes-logica.mjs"))) === null &&
      conteudoSuspeito("PUBLICAR-VERSAO.mjs", buf(pubMjs)) === null);
  }
  // 4: blob do link com quebra explicita, sem newline literal na expansao
  check("pos-2.20 (4) link .sh printf com quebra explicita",
    linkSh.includes("printf '%s\\n' \"$novo_link\"") &&
    !linkSh.includes("${novo_link:+$novo_link\n}"));
  // 5: primeira abertura busca link (padrao vazio)
  check("pos-2.20 (5) padrao sem servidor busca o link atual",
    desk.includes("server_url: String::new()") &&
    desk.includes('assert_eq!(Config::default().server_url, "");') &&
    norm("desktop/src/main.js").includes("usaLinkDeTunel(config.server_url)"));
  // 27: download executavel contornavel fechado
  check("pos-2.20 (27) extensao perigosa normaliza contornos",
    desk.includes("fn extensao_perigosa_download") &&
    desk.includes('"msix"') && desk.includes('"lnk"') &&
    desk.includes('"html"') && desk.includes("extensao_perigosa_download(&nome_pedido)") &&
    desk.includes("ultimo trecho da URL"));
  // 28/29: navegacao data/blob/about e tauri.localhost com porta
  check("pos-2.20 (28/29) data/blob/about restritos; tauri.localhost estrito",
    desk.includes("fn data_mediatype") &&
    desk.includes('url.path() == "blank"') &&
    desk.includes("matches!(url.port(), None | Some(80))") &&
    desk.includes("tela interna do aplicativo"));
  // 30-53: workflow/release/assinatura
  check("pos-2.20 (30-53) workflow release sem corrida nem rebaixar latest",
    workflow.includes("'fst-release'") &&
    // pos-2.29 (32): shellcheck pinado por imagem, nao o do runner
    workflow.includes("SHELLCHECK_SHA256:") &&
    workflow.includes('"$shellcheck_bin" -S warning') &&
    !workflow.includes("command -v shellcheck") &&
    workflow.includes('FST_${versao}_x64-setup.exe') &&
    workflow.includes("nao rebaixo") &&
    pubMjs.includes("trusted comment") &&
    pubMjs.includes("nao e o da versao"));
  // link/supervisao/PID
  check("pos-2.20 link vigia confere PID+criacao e blob exato",
    linkPs1.includes("PaiCriado") &&
    linkPs1.includes("StartTime.Ticks") &&
    linkPs1.includes("ProcessoNosso $ServidorPid") &&
    linkPs1.includes("fst-link-blob-") &&
    linkBat.includes("127.0.0.1:%PORTA% *") &&
    linkBat.includes('findstr /R /C:" %SERVIDOR_PID% "'));
  // scripts/porta octal
  check("pos-2.20 porta sem octal/overflow em bat e sh",
    linkBat.includes(":porta_zeros") && iniciarBat.includes(":porta_zeros") &&
    linkSh.includes("fn normalizar_porta") === false &&
    linkSh.includes("normalizar_porta()") &&
    iniciarSh.includes('PORTA="${PORTA#0}"') &&
    // pos-2.29 (30): symlink resolvido antes do cd
    linkSh.includes('while [ -L "$_fst_script" ]') &&
    linkSh.includes('cd "$(dirname "$_fst_script")" || exit 1') &&
    !linkSh.includes('cd "$(dirname "$0")"') &&
    cloudSh.includes("ipv4_valido()") &&
    !cloudSh.includes("grep -Eq '^[0-9a-f]{64}$'"));
  // Docker/compose/coturn/Caddy/instalador
  check("pos-2.20 infra coturn sem cli/tls, caddy admin local, health porta",
    // 2.22.1: flags antigas removidas no coturn 4.19 (desconhecidas)
    // pos-2.31.1 (27): comentario cita as flags removidas; o que
    // nao pode e elas como argumento do comando
    !compose.includes('"--no-cli"') && !compose.includes('"--no-dtls"') &&
    !compose.includes('"--no-loopback-peers"') &&
    compose.includes("--no-tls") && compose.includes("--no-multicast-peers") &&
    compose.includes("::ffff:0:0-::ffff:ffff:ffff") &&
    caddy.includes("admin localhost:2019") &&
    dockerfile.includes("${FST_PORT:-3000}") &&
    // 2.21.1: HEALTHCHECK de Dockerfile so aceita CMD (CMD-SHELL e
    // sintaxe do compose e derrubou o docker build no CI em 4s).
    !dockerfile.includes("CMD-SHELL") &&
    // 2.26.0: HEALTHCHECK em forma exec conferindo o corpo ok
    // pos-2.29 (30/31): health confere o corpo EXATO, nao so 200
    dockerfile.includes('CMD ["sh", "-c", "test \\"$(curl -q -fsS') &&
    dockerfile.includes('\\"status\\":\\"ok\\"') &&
    // 2.21.2: aspa solta no fim da linha do caddy validate derrubava
    // o passo com bash exit 2 DEPOIS do build (77s); a linha certa e
    // entrypoint caddy + servico caddy + comando validate, sem aspa.
    workflow.includes(
      "docker compose run --rm --no-deps --entrypoint caddy caddy validate --config /etc/caddy/Caddyfile\n") &&
    !workflow.includes("Caddyfile'\n") &&
    cloudSh.includes("docker-compose-plugin"));
  // 78-81 baixos
  check("pos-2.20 (78-81) desktop miudezas, compilar node/placeholder, docs",
    desk.includes("symlink_metadata") &&
    compilarBat.includes('findstr /R "^v[2-9][0-9][0-9]*\\."') &&
    compilarBat.includes("validar-updater") &&
    prepararBat.includes('findstr /R "^v[2-9][0-9][0-9]*\\."') &&
    norm("desktop/README.md").includes("--no-sign --bundles nsis") &&
    norm("README.md").includes("botão do mouse"));
}

// --- 2.20.0 cliente: contraste/acessibilidade (1, 12-19, 54-65) ---
{
  const norm220 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app220 = norm220("web/app.js");
  const css220 = norm220("web/style.css");
  const html220 = norm220("web/index.html");
  // 61 tema inválido normaliza; dispositivo válido; Ônix padrão
  check("2.20 (61) tema invalido vira onix, dispositivo vale",
    normalizeThemeId("nao-existe") === "onix" &&
    normalizeThemeId("") === "onix" &&
    normalizeThemeId("dispositivo") === "dispositivo" &&
    normalizeThemeId("menta") === "menta" &&
    VALID_THEME_IDS.includes("onix") &&
    normalizeSettings({ theme: "lixo" }).theme === "onix");
  // 58 inicial do avatar >=4.5 com branco em todo matiz
  let avatarOk = true;
  for (let h = 0; h < 360; h += 5) {
    const name = "user" + h;
    const m = /hsl\((\d+) (\d+)% (\d+)%\)/.exec(avatarInitialColor(name));
    if (!m) { avatarOk = false; break; }
    const lum = hslLuminance(+m[1], +m[2] / 100, +m[3] / 100);
    if (contrastWithLuminance(1, lum) < 4.5) { avatarOk = false; break; }
  }
  check("2.20 (58) inicial avatar contraste >=4.5", avatarOk);
  // 1 cargo: cor ajustada >=4.5 contra pior fundo de cada família
  let roleOk = true;
  const bgLums = [0.018, 0.055, 0.085, 0.42, 0.70];
  for (let h = 0; h < 360; h += 15) {
    for (const bg of bgLums) {
      const light = bg > 0.2;
      const hex = "#" + [h, (h + 120) % 360, (h + 240) % 360]
        .map((x) => Math.round(128 + 127 * Math.sin(x * Math.PI / 180))
          .toString(16).padStart(2, "0")).join("");
      const out = readableNameColor(hex, light, bg);
      const m = /hsl\((\d+) (\d+)% (\d+)%\)/.exec(out);
      if (!m) continue; // hex válido também aceito abaixo
      const lum = hslLuminance(+m[1], +m[2] / 100, +m[3] / 100);
      if (contrastWithLuminance(lum, bg) < 4.45) roleOk = false;
    }
  }
  check("2.20 (1) cargo legivel em degrade/claro/escuro", roleOk &&
    app220.includes("function readableRoleColor") &&
    app220.includes("roleBgLuminance()"));
  // 1 contraste CSS: parser com cascata (ordem + seletor de tema)
  const cssClean = css220.replace(/\/\*[\s\S]*?\*\//g, "");
  const rules220 = [];
  { let i = 0;
    while (i < cssClean.length) {
      const open = cssClean.indexOf("{", i);
      if (open < 0) break;
      const sel = cssClean.slice(i, open).trim();
      let depth = 1, j = open + 1;
      while (j < cssClean.length && depth) {
        if (cssClean[j] === "{") depth++;
        else if (cssClean[j] === "}") depth--;
        j++;
      }
      const body = cssClean.slice(open + 1, j - 1);
      if (sel.startsWith("@")) {
        for (const m of body.matchAll(/([^{}]+)\{([^{}]*)\}/g))
          rules220.push([m[1].trim(), m[2]]);
      } else rules220.push([sel, body]);
      i = j;
    } }
  const vars220 = (theme) => {
    const vars = {};
    for (const [sel, body] of rules220) {
      const sels = sel.split(",").map((x) => x.trim());
      if (!sels.some((x) => x === ":root" ||
          x === `[data-theme="${theme}"]`)) continue;
      for (const m of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g))
        vars[m[1]] = m[2].trim();
    }
    return vars;
  };
  const parse220 = (v, vars, d = 0) => {
    if (!v || d > 5) return null;
    v = v.trim();
    const vm = /^var\((--[\w-]+)\)$/.exec(v);
    if (vm) return parse220(vars[vm[1]], vars, d + 1);
    if (/^#[0-9a-fA-F]{6}$/.test(v))
      return [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)).concat(1);
    const m = /^rgba?\(([^)]+)\)$/.exec(v);
    if (m) { const q = m[1].split(",").map(Number);
      return [q[0], q[1], q[2], q.length > 3 ? q[3] : 1]; }
    return null;
  };
  const comp220 = (fg, bg) =>
    fg.slice(0, 3).map((c, i) => c * fg[3] + bg[i] * (1 - fg[3]));
  const lum220 = (rgb) => {
    const f = (c) => { c /= 255;
      return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
    return .2126 * f(rgb[0]) + .7152 * f(rgb[1]) + .0722 * f(rgb[2]);
  };
  const themes220 = ["onix", "escuro", "cinza", "claro", "menta",
    "por-do-sol", "lavanda", "algodao-doce", "limao", "ceu", "areia",
    "rosa-pastel", "crepusculo", "neon", "floresta", "vinho", "oceano",
    "ametista", "terra", "azul-royal"];
  let minContrast = 99, worst220 = "";
  for (const theme of themes220) {
    const vars = vars220(theme);
    const stops = [...(vars["--app-bg"] || "")
      .matchAll(/#[0-9a-fA-F]{6}/g)].map((m) => m[0]);
    const bases = stops.length
      ? stops.map((h) => parse220(h, vars).slice(0, 3))
      : [parse220(vars["--bg-0"], vars).slice(0, 3)];
    for (const t of ["--text-dim", "--text-faint", "--green-text",
                     "--red-text", "--yellow-text"]) {
      const tc = parse220(vars[t], vars);
      if (!tc) { minContrast = 0; worst220 = theme + " " + t; continue; }
      for (const s of ["--bg-0", "--bg-1", "--bg-2", "--bg-3",
                       "--bg-hover", "--bg-active", "--overlay",
                       "--accent-soft", "--mention-bg", "--mentioned-bg"]) {
        const sc = parse220(vars[s], vars);
        if (!sc) continue;
        for (const stop of bases) {
          const layered = ["--overlay", "--accent-soft", "--mention-bg",
            "--mentioned-bg"].includes(s);
          const base = layered
            ? comp220(parse220(vars["--bg-1"], vars), stop) : stop;
          const bg = comp220(sc, base);
          const fg = comp220(tc, bg);
          const r = contrastWithLuminance(lum220(fg), lum220(bg));
          if (r < minContrast) {
            minContrast = r; worst220 = `${theme} ${t} sobre ${s}`;
          }
        }
      }
    }
  }
  check("2.20 (1) texto secundario/semantico >=4.5 todos temas",
    minContrast >= 4.5, worst220 + " " + minContrast.toFixed(2));
  check("2.20 (1) occ-live/conn-on usam cor semantica",
    css220.includes(".occ-live") && css220.includes("var(--red-text") &&
    css220.includes("#conn-status.conn-on") &&
    css220.includes("var(--green-text"));
  // 12/13/14 pilha visual, Esc, foco
  check("2.20 (12) Esc pela pilha visual, chamada/regras consomem",
    pickTopLayer([{ id: "rules", kind: "rules-modal", z: 140, seq: 9 },
                  { id: "call", kind: "call-modal", z: 170, seq: 1 }]).id === "call" &&
    pickTopLayer([{ id: "a", z: 140, seq: 1 },
                  { id: "b", z: 140, seq: 2 }]).id === "b" &&
    escapeLayerPlan("call-modal") === "consume" &&
    escapeLayerPlan("rules-modal") === "consume" &&
    escapeLayerPlan("emoji-panel") === "close" &&
    escapeLayerPlan(null) === "none" &&
    app220.includes("function topOpenLayer()") &&
    app220.includes("escapeLayerPlan(layer.kind)"));
  check("2.20 (13) chamada/regras foco capturado e devolvido, anunciam",
    // Pos-2.35.0 (1): com o fundo inert, o dialogo recebe o foco e
    // o retorno (compositor) e capturado antes e devolvido ao fechar.
    app220.includes("focusReturnCandidate") &&
    html220.includes('aria-labelledby="call-title"') &&
    html220.includes('aria-describedby="rules-accept-note"'));
  check("2.20 (14) trava Tab lightbox/menu/emoji/paineis",
    app220.includes("function layerFocusables(layer)") &&
    app220.includes('"lightbox"') && app220.includes('"context-menu"') &&
    app220.includes('"emoji-panel"') &&
    app220.includes('"mentions-panel"') &&
    app220.includes("topOpenLayer()"));
  // 15 aninhados/Tab massa
  check("2.20 (15) linhas sem interativo aninhado + roving",
    app220.includes('class="row-primary" tabindex="-1" data-text-channel') &&
    app220.includes('class="row-primary" tabindex="-1" data-dm') &&
    app220.includes('class="row-primary" tabindex="-1" data-jump') &&
    app220.includes("function wireRovingList") &&
    app220.includes("function wireRovingGrid") &&
    !app220.includes('class="channel ${!state.dmCurrent') === false &&
    app220.includes('el.setAttribute("role", "group")'));
  // 16/17 spoiler/citacao
  const deepQuote = "> ".repeat(30) + "fim";
  const deepOut = formatContent(deepQuote);
  check("2.20 (16/17) spoiler leitor tela + teto aninhamento",
    formatContent("||segredo||").includes('aria-hidden="true"') &&
    formatContent("||segredo||").includes('aria-expanded="false"') &&
    (deepOut.match(/<blockquote/g) || []).length <= FORMAT_MAX_DEPTH + 1 &&
    deepOut.includes("fim") &&
    formatContent("> ||segredo||").includes("md-spoiler"));
  // 18/62/63/64 CSS
  check("2.20 (18/62/63) cabecalho 901-950, palco fluido, forced-colors",
    css220.includes("901px") && css220.includes("950px") &&
    css220.includes("1401px") && css220.includes("1600px") &&
    css220.includes("forced-colors: active") &&
    css220.includes("pointer: coarse"));
  // 19 busca DM
  check("2.20 (19) busca DM so aceita pendencia atual",
    dmSearchAcceptPlan(
      { pending: true, generation: 3, nick: "Bia", query: "oi" },
      { generation: 3, nick: "bia", query: "oi" }) === true &&
    dmSearchAcceptPlan(
      { pending: true, generation: 3, nick: "Bia", query: "oi" },
      { generation: 2, nick: "Bia", query: "oi" }) === false &&
    dmSearchAcceptPlan(
      { pending: false, generation: 3, nick: "Bia", query: "oi" },
      { generation: 3, nick: "Bia", query: "oi" }) === false &&
    app220.includes("dmSearchAcceptPlan(current"));
  // 54 tablist
  check("2.20 (54) tablist setas/Home/End/orientacao",
    tablistNextIndex(0, "ArrowRight", 3, "horizontal") === 1 &&
    tablistNextIndex(0, "ArrowLeft", 3, "horizontal") === 2 &&
    tablistNextIndex(1, "ArrowDown", 3, "vertical") === 2 &&
    tablistNextIndex(1, "ArrowRight", 3, "vertical") === -1 &&
    tablistNextIndex(1, "Home", 3, "horizontal") === 0 &&
    tablistNextIndex(1, "End", 3, "horizontal") === 2 &&
    app220.includes("function wireTablist") &&
    html220.includes('id="admin-tab-overview"'));
  // 55 combobox
  check("2.20 (55) autocomplete combobox",
    html220.includes('role="combobox"') &&
    html220.includes('aria-controls="autocomplete-box"') &&
    app220.includes('id="ac-option-${i}"') &&
    app220.includes('aria-activedescendant", "ac-option-"'));
  // 56 aria-live
  check("2.20 (56) aria-live sem repeticao",
    html220.includes('id="live-polite"') &&
    html220.includes('id="live-assertive"') &&
    app220.includes("function announce(") &&
    app220.includes("toastGeneration") &&
    app220.includes("typingBar.textContent !== typingText"));
  // 57 scroll hint
  check("2.20 (57) scroll hint display none/foco",
    scrollHintPlan({ rest: 100, displayNone: true, focused: true })
      .visible === false &&
    scrollHintPlan({ rest: 100, displayNone: true, focused: true })
      .moveFocus === true &&
    scrollHintPlan({ rest: 100, displayNone: false, focused: false })
      .tabIndex === 0 &&
    scrollHintPlan({ rest: 10, displayNone: false, focused: false })
      .ariaHidden === true);
  // 59 admin snapshot
  check("2.20 (59) admin snapshot foco/select/rolagem",
    app220.includes("restoreAdminFocusAndScroll") &&
    app220.includes("focusOnly: true") &&
    app220.includes("adminIsOpen() ? captureAdminEdits() : null"));
  // 60 upload geracao
  const gate220 = createGenerationGate();
  const g1 = gate220.begin(), g2 = gate220.begin();
  check("2.20 (60) upload avatar/banner geracao",
    gate220.isCurrent(g1) === false && gate220.isCurrent(g2) === true &&
    app220.includes("avatarUploadGate.invalidate()") &&
    app220.includes("bannerUploadGate.isCurrent(generation)"));
  // 64 custos
  check("2.20 (64) speaking stride/ducking economico",
    speakingRms(new Uint8Array([128, 255, 128, 0]), 2) ===
      speakingRms(new Uint8Array([128, 128])) &&
    app220.includes("speakingRms(peer.analyserData, 4)") &&
    app220.includes("speakingTick % 11"));
  // 65 emoji setas
  check("2.20 (65) emoji grade colunas reais",
    emojiGridNextIndex(0, "ArrowDown", 8, 40) === 8 &&
    emojiGridNextIndex(9, "Home", 8, 40) === 8 &&
    emojiGridNextIndex(9, "End", 8, 40) === 15 &&
    emojiGridNextIndex(0, "PageDown", 8, 40) === 32 &&
    app220.includes("emojiPanelNextIndex(i, e.key, cols, btns.length,"));
}


  // --- auditoria pós-2.21.2 (itens cliente) ---
  const app2212 = app, html2212 = fs.readFileSync(
    path.join(dir, "web", "index.html"), "utf8");
  // 2 espaço: ação local não alterna o YouTube junto
  check("pós-2.21.2 (2) espaço local não pausa o YouTube",
    ytSpaceShouldToggle({ code: "Space", hasCurrent: true,
      watching: true, localAction: false }) === true &&
    ytSpaceShouldToggle({ code: "Space", hasCurrent: true,
      watching: true, localAction: true }) === false &&
    ytSpaceShouldToggle({ code: "Space", repeat: true,
      hasCurrent: true, watching: true }) === false &&
    ytSpaceShouldToggle({ code: "Space", ctrlKey: true,
      hasCurrent: true, watching: true }) === false &&
    ytSpaceShouldToggle({ code: "Space", hasCurrent: false,
      watching: true }) === false &&
    ytSpaceShouldToggle({ code: "Space", hasCurrent: true,
      watching: true, shortcutSpace: true }) === false &&
    SPACE_LOCAL_ACTION_SELECTOR.includes("[tabindex]") &&
    SPACE_LOCAL_ACTION_SELECTOR.includes("a[href]") &&
    app2212.includes("t.closest(SPACE_LOCAL_ACTION_SELECTOR)"));
  // 11 foto/banner/ícone: origem e dimensões limitadas antes do decode
  const pngHead = new Uint8Array(24);
  pngHead.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  pngHead.set([0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52], 8); // IHDR
  pngHead.set([0, 0, 0x1f, 0x40, 0, 0, 0x0f, 0xa0], 16); // 8000x4000
  const jpgHead = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0, 16,
    0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
    0xff, 0xc0, 0, 17, 8, 0x07, 0x80, 0x0a, 0x00]); // SOF0 2560x1920
  const webpHead = new Uint8Array(30);
  webpHead.set([... "RIFF"].map((c) => c.charCodeAt(0)), 0);
  webpHead.set([... "WEBP"].map((c) => c.charCodeAt(0)), 8);
  webpHead.set([... "VP8X"].map((c) => c.charCodeAt(0)), 12);
  webpHead.set([0xff, 0x03, 0x00, 0xc7, 0x02, 0x00], 24); // 1024x712
  check("pós-2.21.2 (11) imagem de perfil com limite de decode",
    profileImageSourceCheck({ name: "foto.png", size: 1000 }).ok &&
    !profileImageSourceCheck({ name: "foto.gif", size: 1000 }).ok &&
    !profileImageSourceCheck({ name: "foto.png", size: 0 }).ok &&
    !profileImageSourceCheck({ name: "foto.jpg",
      size: PROFILE_IMAGE_SOURCE_MAX_BYTES + 1 }).ok &&
    decodedImageSizeCheck(8000, 4000).ok &&
    !decodedImageSizeCheck(20000, 20000).ok &&
    !decodedImageSizeCheck(12001, 10).ok &&
    !decodedImageSizeCheck(0, 100).ok &&
    imageHeaderSize(pngHead).width === 8000 &&
    imageHeaderSize(pngHead).height === 4000 &&
    imageHeaderSize(jpgHead).width === 2560 &&
    imageHeaderSize(jpgHead).height === 1920 &&
    imageHeaderSize(webpHead).width === 1024 &&
    imageHeaderSize(webpHead).height === 712 &&
    imageHeaderSize(new Uint8Array([1, 2, 3])) === null &&
    (app2212.match(/await loadProfileImage\(file\)/g) || []).length === 3);
  // 15 admin: canais pela posição da categoria, não pelo UUID
  const cats15 = [{ id: "zzzz-uuid", name: "Jogos", position: 0 },
                  { id: "aaaa-uuid", name: "Conversa", position: 1 }];
  const chans15 = [
    { id: "c1", name: "geral", type: "text", category_id: "aaaa-uuid", position: 0 },
    { id: "c2", name: "fps", type: "text", category_id: "zzzz-uuid", position: 0 },
    { id: "c3", name: "avisos", type: "text", category_id: null, position: 0 },
    { id: "c4", name: "sala", type: "voice", category_id: "zzzz-uuid", position: 0 },
  ];
  check("pós-2.21.2 (15) admin canais sem ordenar por UUID",
    adminChannelsOrdered(chans15, cats15).map((c) => c.id).join(",") ===
      "c3,c2,c1,c4" &&
    app2212.includes("adminChannelsOrdered(snap.channels, snap.categories)"));
  // 16 Home/End emoji dentro da grade/categoria atual
  check("pós-2.21.2 (16) Home/End emoji na linha da categoria",
    // grade começa no 9 (categoria anterior tinha 9), 8 colunas:
    // índice 20 = linha local 1 (11..18 global), Home=17? não:
    // local 11 -> linha 8..15 local -> 17..24 global
    emojiPanelNextIndex(20, "Home", 8, 100, 9, 24) === 17 &&
    emojiPanelNextIndex(20, "End", 8, 100, 9, 24) === 24 &&
    emojiPanelNextIndex(32, "End", 8, 100, 9, 24) === 32 && // última linha curta
    emojiPanelNextIndex(20, "ArrowDown", 8, 100, 9, 24) === 28 &&
    emojiPanelNextIndex(20, "ArrowLeft", 8, 100, 9, 24) === 19);
  // 17 busca DM: button fechado
  check("pós-2.21.2 (17) busca DM fecha o button do resultado",
    /<\/div><\/button>\r?\n\s*<\/div>`\)\.join\(""\)/.test(app2212));
  // 18 inicial do avatar com emoji inteiro
  check("pós-2.21.2 (18) inicial do avatar não parte emoji",
    avatarInitial("🔥Rafael") === "🔥" &&
    avatarInitial("👨‍👩‍👧família") === "👨‍👩‍👧" &&
    avatarInitial("rafael") === "R" &&
    avatarInitial("  bia") === "B" &&
    avatarInitial("") === "?" &&
    !app2212.includes(".charAt(0).toUpperCase()"));
  // 19 prévias com safeMediaUrl
  check("pós-2.21.2 (19) prévias foto/banner com safeMediaUrl",
    app2212.includes('safeMediaUrl(state.profile && state.profile.banner, "image")') &&
    app2212.includes('safeMediaUrl(state.profile && state.profile.avatar, "image")') &&
    app2212.includes("safeMediaUrl(preview && preview.image, \"image\")"));
  // 20 campos dinâmicos com rótulo
  check("pós-2.21.2 (20) campos dinâmicos rotulados",
    app2212.includes('aria-label="Editar mensagem"') &&
    app2212.includes('aria-label="Mover ${escapeHtml(p.name)} para outra sala"') &&
    app2212.includes('aria-label="Cargo de ${escapeHtml(p.name)}"') &&
    app2212.includes('aria-label="Nome do cargo ${escapeHtml(r.name)}"') &&
    app2212.includes('aria-label="Nome da categoria nova"') &&
    app2212.includes('aria-label="Categoria do canal ${escapeHtml(c.name)}"') &&
    app2212.includes('input.setAttribute("aria-label",'));
  // 21 avatar próprio no teclado
  check("pós-2.21.2 (21) avatar próprio focável e rotulado",
    html2212.includes('id="my-avatar" tabindex="0" role="button"') &&
    html2212.includes('aria-label="Ver meu perfil"') &&
    app2212.includes('"#my-avatar[tabindex],"'));
  // 22 aplicar-na-hora fora de senha/código/arquivo
  check("pós-2.21.2 (22) aplicar-na-hora não roda em senha/código/arquivo",
    settingsInstantApply("set-echo") === true &&
    settingsInstantApply("set-status") === true &&
    settingsInstantApply("set-dono-senha") === false &&
    settingsInstantApply("set-pin-current") === false &&
    settingsInstantApply("set-pin-new") === false &&
    settingsInstantApply("set-avatar-input") === false &&
    settingsInstantApply("set-banner-input") === false &&
    settingsInstantApply("set-nick") === false &&
    settingsInstantApply("admin-server-name") === false &&
    settingsInstantApply("") === false &&
    app2212.includes("if (!settingsInstantApply(id)) return;"));


// --- auditoria pos-2.21.2: desktop/scripts/infra (1,5-10,27-30) ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const desk = norm("desktop/src-tauri/src/main.rs");
  const iniciarBat = norm("INICIAR.bat");
  const linkBat = norm("INICIAR-COM-LINK.bat");
  const linkSh = norm("iniciar-com-link.sh");
  const cloudSh = norm("instalar-na-nuvem.sh");
  const workflow = norm(".github/workflows/publicar-app.yml");
  const compose = norm("docker-compose.yml");
  const dockerfile = norm("Dockerfile");
  const pubMjs = norm("PUBLICAR-VERSAO.mjs");

  // 1 GRAVE: "delims= eol=" truncava a senha no 1o espaco/e/o/l/=
  check("pos-2.21.2 (1) senha .bat sem truncar (so delims=)",
    !iniciarBat.includes('for /f "delims= eol="') &&
    !linkBat.includes('for /f "delims= eol="') &&
    iniciarBat.includes('for /f "delims=" %%S') &&
    linkBat.includes('for /f "delims=" %%S'));
  // 5 IPv6 literal desktop
  check("pos-2.21.2 (5) IPv6 literal sem [[::1]]",
    desk.includes("strip_prefix('[')") &&
    desk.includes("fn origem_capability") &&
    desk.includes('"http://[::1]:3000"') &&
    desk.includes("assert!(mesma_origem(&v6, &l1))"));
  // 6 dispatch testa a tag que publica
  check("pos-2.21.2 (6) workflow_dispatch testa a tag do input",
    (workflow.match(/ref: \$\{\{ github\.event_name == 'workflow_dispatch' && inputs\.tag/g) || []).length >= 1 &&
    workflow.includes("$env:TAG_RELEASE.TrimStart('v')") &&
    workflow.includes("Tag invalida: $env:TAG_RELEASE"));
  // 7 updater ponta a ponta
  check("pos-2.21.2 (7) updater confere repo/assinatura/latest",
    pubMjs.includes("function verificarAssinaturaMinisign") &&
    pubMjs.includes("blake2b512") &&
    pubMjs.includes("function conferirRelease") &&
    pubMjs.includes("conferir-release") &&
    workflow.includes('validar-updater "${{ github.repository }}"') &&
    workflow.includes("conferir-release $versao") &&
    workflow.includes("Baixar release ja completa p/ conferir"));
  {
    // Vetor oficial minisign (prehashed + legado) na funcao real
    const crypto212 = await import("node:crypto");
    const ini = pubMjs.indexOf("function verificarAssinaturaMinisign");
    const fim = pubMjs.indexOf("\n// PREPARAR-GITHUB", ini);
    const verificar = new Function("crypto",
      pubMjs.slice(ini, fim) + "\nreturn verificarAssinaturaMinisign;")(
      crypto212.default);
    const pub212 = Buffer.from(
      "untrusted comment: minisign public key X\n" +
      "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3\n")
      .toString("base64");
    const sigPre = Buffer.from(
      "untrusted comment: signature from minisign secret key\n" +
      "RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n" +
      "trusted comment: timestamp:1556193335\tfile:test\n" +
      "y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==")
      .toString("base64");
    const sigLeg = Buffer.from(
      "untrusted comment: signature from minisign secret key\n" +
      "RWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=\n" +
      "trusted comment: timestamp:1555779966\tfile:test\n" +
      "QtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==")
      .toString("base64");
    let okPre = true, okLeg = true, barraErrado = false;
    try { verificar(pub212, sigPre, Buffer.from("test"), "test"); }
    catch { okPre = false; }
    try { verificar(pub212, sigLeg, Buffer.from("test"), "test"); }
    catch { okLeg = false; }
    try { verificar(pub212, sigPre, Buffer.from("Test"), "test"); }
    catch { barraErrado = true; }
    check("pos-2.21.2 (7) minisign prehashed/legado vale, errado barra",
      okPre && okLeg && barraErrado);
  }
  // 8 pendentes nao sobrescrevem mudanca mais nova
  check("pos-2.21.2 (8) atalhos/presenca pendentes invalidados",
    desk.includes("fn invalidar_atalhos_pendentes") &&
    desk.includes("fn invalidar_presenca_pendente") &&
    desk.includes("geracao_esperada") &&
    (desk.match(/invalidar_atalhos_pendentes\(\)/g) || []).length >= 3);
  // 9 autostart re-registra p/ ganhar --minimized
  // Pos-2.35.2 itens 9/23: nao re-registra SEMPRE mais — so se
  // a entrada falta/diverge (caminho velho, sem --minimized,
  // so HKLM), com pos-conferencia do registro real. O check
  // antigo pinava o comportamento anterior.
  check("pos-2.21.2 (9) autostart re-registra se falta/diverge (--minimized)",
    desk.includes("Re-registra so se falta/diverge") &&
    desk.includes("fn entrada_autostart_atual") &&
    desk.includes("fn divergencia_autostart") &&
    !desk.includes("Ok(atual) if atual == cfg.autostart"));
  // 10 Docker/TURN teste + instalador coturn nobody
  check("pos-2.21.2 (10) coturn nobody legivel + instalador confere TURN",
    cloudSh.includes("sudo chown 65534:65534 coturn.conf") &&
    cloudSh.includes("Aguardando o TURN (coturn) ouvir em 3478") &&
    // 2.22.3: compose-up saiu do CI (bloqueava publicar o app);
    // quem usa nuvem confere saude/TURN no instalador
    !workflow.includes("docker compose up") &&
    compose.includes("dono nobody/65534"));
  // 2.22.1: FST_DONO_SENHA vazia (compose/CI sempre injetam) =
  // sem dono, nao derruba o servidor; instalador nao grava vazia.
  check("2.22.1 dono vazio nao derruba (CI/compose/instalador)",
    workflow.includes('FST_DONO_SENHA: ""') &&
    compose.includes("FST_DONO_SENHA: ${FST_DONO_SENHA:-}") &&
    cloudSh.includes('if [ -n "$FST_DONO_SENHA" ]; then') &&
    norm("src/main.rs").includes("FST_DONO_SENHA vazia = sem senha de dono"));
  // 2.22.2: command do coturn em LISTA — na forma texto o
  // comentario dentro do bloco virava argumento e o ";" de
  // "padrao;" truncava min-port/quotas/denied-peer/no-multicast
  // no compose renderizado (provado com compose config real).
  check("2.22.2 coturn command lista sem truncar + CI robusto",
    compose.includes('command:\n      - "-c"') &&
    !compose.includes("command: >") &&
    compose.includes('"-' + '-denied-peer-ip=127.0.0.0-127.255.255.255"') &&
    compose.includes('"-' + '-no-multicast-peers"') &&
    workflow.includes("comando coturn renderizado sem"));
  // 27 capability retry + link repo
  check("pos-2.21.2 (27) capability retry e link no mesmo repo",
    desk.includes("CAPABILITY_CONTADOR") &&
    desk.includes(".retain(|o| o != &origem)") &&
    desk.includes("tento de novo na próxima") &&
    pubMjs.includes("ARQUIVOS_LINK_REPO") &&
    pubMjs.includes("function conferirLinkRepo"));
  // 28 .env duplicado + grupo docker
  check("pos-2.21.2 (28) .env duplicado recusa; grupo docker sempre",
    cloudSh.includes("chave duplicada") &&
    cloudSh.includes('usuario_docker="$SUDO_USER"') &&
    cloudSh.includes('"$SUDO_UID"') &&
    cloudSh.includes("usermod -aG docker"));
  // 29 limpeza link/orfaos/release/temporario
  check("pos-2.21.2 (29) limpeza tmp/orfaos/release/corrompido",
    // pos-2.29 (28): temporario imprevisivel + rename, limpo no erro
    pubMjs.includes('".tmp-fst-" + crypto.randomBytes(8)') &&
    pubMjs.includes("fs.renameSync(tmp, p)") &&
    pubMjs.includes("fs.unlinkSync(tmp)") &&
    linkSh.includes(".cloudflared-bin.*") &&
    cloudSh.includes('mktemp .env.tmp.XXXXXX') &&
    workflow.includes("delete-asset") &&
    desk.includes('starts_with("config.json.corrompido-")'));
  // 30 atalho antigo/senha fraca/downloads timeout/pacotes pinados
  check("pos-2.21.2 (30) atalho antigo, senha fraca, timeout, pinos",
    desk.includes("WH_KEYBOARD_LL") &&
    !desk.includes("RegisterHotKey(") &&
    linkBat.includes("menos de 12 caracteres") &&
    // pos-2.29 (30): comprimento em CARACTERES, nao bytes/locale
    linkSh.includes('comprimento_texto "$FST_SENHA"') &&
    linkSh.includes('comprimento_texto "$FST_DONO_SENHA"') &&
    cloudSh.includes('comprimento_texto "$FST_SENHA"') &&
    cloudSh.includes('comprimento_texto "$senha"') &&
    !linkSh.includes('"${#FST_SENHA}" -lt 12') &&
    !cloudSh.includes('"${#FST_SENHA}" -lt 12') &&
    linkBat.includes("-TimeoutSec 120") &&
    linkSh.includes("--speed-limit 1024") &&
    linkSh.includes("wget --timeout=30") &&
    iniciarBat.includes("--max-time 2") &&
    pubMjs.includes("GIT_HTTP_LOW_SPEED_TIME") &&
    dockerfile.includes("'curl=8.14.1-*'") &&
    cloudSh.includes("versao_candidata") &&
    cloudSh.includes("Acquire::Retries=3"));
  // pos-2.21.2 servidor (14/24/25): texto do automod nao isenta
  // moderador; anexo exige sessao; curl sempre com -q primeiro
  const mainSrv = norm("src/main.rs");
  const indexSrv = norm("web/index.html");
  const appSrv = norm("web/app.js");
  check("pos-2.21.2 (14/24/25) automod moderador, anexo autenticado, curl -q",
    indexSrv.includes("moderador também é barrado") &&
    !indexSrv.includes("menos dono e moderadores") &&
    mainSrv.includes("fn upload_authorized") &&
    mainSrv.includes("/api/upload-session") &&
    appSrv.includes("refreshUploadSession") &&
    [iniciarBat, linkBat, linkSh, cloudSh, dockerfile, workflow, compose]
      .every((t) => !/curl (?!-q )-[a-zA-Z]/.test(t) &&
                     !t.includes('"curl", "-fsS"')));
}

// pos-2.22.0 (2.23.0): cliente/servidor/infra otimizacao e correcoes
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const app223=norm("web/app.js"), html223=norm("web/index.html"), sw223=norm("web/sw.js");
  const main223=norm("src/main.rs"), wf223=norm(".github/workflows/publicar-app.yml");
  const pub223=norm("PUBLICAR-VERSAO.mjs"), desk223=norm("desktop/src-tauri/src/main.rs");
  const deskJs223=norm("desktop/src/main.js"), compose223=norm("docker-compose.yml");
  const caddy223=norm("Caddyfile"), docker223=norm("Dockerfile");
  check("2.23.0 cliente voz/presenca/roving sem recriar nem varrer",
    app223.includes("data-voice-occupants=") && app223.includes("schedulePresenceRender") &&
    app223.includes("rovingMsgEl") && !app223.includes("observe(document.body"));
  check("2.23.0 cliente acoes delegadas/emoji/cache/template/sw",
    app223.includes("ensureMsgActions") && app223.includes("wireMessagesDelegation") &&
    app223.includes("buildEmojiPanelOnce") && app223.includes("escapeHtml(it.label)") &&
    app223.includes("renderContentCache") && html223.includes('id="tpl-settings-modal"') &&
    html223.includes('id="tpl-admin-modal"') && app223.includes('decoding="async"'));
  check("2.23.0 servidor gzip/fila/watchdog/corpo/presenca",
    main223.includes("flate2") || norm("Cargo.toml").includes("flate2"));
  check("2.23.0 workflow sem compose-up, cache testes, npm ignore-scripts",
    !wf223.includes("docker compose up") && wf223.includes("--ignore-scripts") &&
    wf223.includes("actions/cache@"));
  check("2.23.0 desktop shim/csp/download sem token",
    desk223.includes("url_sem_token") && deskJs223.includes("buscaLinkIntervalo"));
  check("2.23.0 docker/compose/caddy otimizados",
    compose223.includes("memswap_limit") && caddy223.includes("encode zstd gzip") &&
    docker223.includes("CARGO_INCREMENTAL=0"));
}


// pos-2.23.0 (2.24.0): 44 itens correcoes/otimizacao
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const app=norm("web/app.js"), css=norm("web/style.css"), html=norm("web/index.html");
  const sw=norm("web/sw.js"), main=norm("src/main.rs"), wf=norm(".github/workflows/publicar-app.yml");
  const desk=norm("desktop/src-tauri/src/main.rs"), deskJs=norm("desktop/src/main.js");
  const compose=norm("docker-compose.yml"), docker=norm("Dockerfile"), caddy=norm("Caddyfile");
  check("2.24.0 cliente formato com teto e previa descartavel",
    app.includes("FORMAT_MAX_NODES = 160") && app.includes("FORMAT_MAX_SPOILERS") &&
    app.includes("function shouldDropPreview") && app.includes("bufferedAmount"));
  check("2.24.0 cliente notificacao/upload/lazy/sw seguro",
    app.includes("function showPageNotification") && app.includes("function xhrUploadJson") &&
    app.includes("ensureLazyModal") && sw.includes("safePushUrl") &&
    html.includes('autocomplete="username"'));
  check("2.24.0 cliente contraste fora do onix e theme-color css",
    css.includes("--theme-color:") && css.includes("--red-text") &&
    !app.includes("const THEME_COLORS = {"));
  check("2.24.0 servidor flood/etag/no-store/strip",
    main.includes("no-store") && norm("Cargo.toml").includes('strip = "symbols"') &&
    !docker.includes("CMD-SHELL"));
  check("2.24.0 workflow link nao dispara suite, sem compose-up",
    // pos-2.29 (32): SEM paths-ignore (valia p/ tag e pulava a
    // release); pulo so-link/so-docs e decisao do job preparar,
    // so main/PR — tag/dispatch nunca pulam
    !wf.includes("\n    paths-ignore:") &&
    wf.includes("grep -Ev '^(link-atual\\.txt|.*\\.md|\\.github/dependabot\\.yml)$'") &&
    wf.includes("tag/dispatch nunca pulam") &&
    !wf.includes("docker compose up"));
  check("2.24.0 desktop/infra presentes",
    desk.length > 1000 && deskJs.length > 1000 && compose.includes("coturn") &&
    caddy.includes("admin localhost:2019"));
}

// correcao 2.24.2: pasta temporaria restrita do Windows nao pode
// criar a pasta-mae (create_dir_all derrubou o cargo test da tag
// v2.24.1: salvamento impossivel virava sucesso)
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const main=norm("src/main.rs");
  const trecho=main.slice(main.indexOf("fn windows_save_tmp_dir"),
    main.indexOf("fn save_data("));
  check("2.24.2 save windows sem create_dir_all na pasta-mae",
    trecho.includes("if !parent.is_dir()") &&
    trecho.includes("std::fs::create_dir(&dir)") &&
    !trecho.includes("create_dir_all(&dir)") &&
    main.includes("save_sem_pasta_mae_nao_cria_pasta_nem_grava"));
}

// 2.25.0: 16 itens auditoria pos-2.24.2
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const main=norm("src/main.rs"), app=norm("web/app.js"), html=norm("web/index.html"),
    wf=norm(".github/workflows/publicar-app.yml"), prep=norm("PREPARAR-GITHUB.bat"),
    inst=norm("instalar-na-nuvem.sh"), compose=norm("docker-compose.yml");
  check("2.25.0 preparar primeira vez symbolic-ref", prep.includes("symbolic-ref --short HEAD"));
  check("2.25.0 shutdown sem regressao", main.includes("begin_shutdown") && main.includes("flush_save_final"));
  check("2.25.0 xff gate + trusted proxies", main.includes("FST_TRUSTED_PROXY_IPS"));
  check("2.25.0 coturn hash sudo + compose name", inst.includes("sudo sha256sum") && compose.includes("name: fst"));
  check("2.25.0 cliente defer/referrer/alert/mqdefault",
    html.includes("defer") && html.includes('role="alert"') &&
    app.includes("referrerpolicy") && app.includes("mqdefault"));
  check("2.25.0 CI cache testes", wf.includes("actions/cache"));
}

// 2.26.0: 42 itens auditoria pos-2.25.0
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const app=norm("web/app.js"), css=norm("web/style.css"), main=norm("src/main.rs"),
    wf=norm(".github/workflows/publicar-app.yml"), prep=norm("PREPARAR-GITHUB.bat"),
    pub=norm("PUBLICAR-VERSAO.mjs"), compose=norm("docker-compose.yml"),
    docker=norm("Dockerfile"), desk=norm("desktop/src-tauri/src/main.rs"),
    deskCargo=norm("desktop/src-tauri/Cargo.toml"), inst=norm("instalar-na-nuvem.sh"),
    link=norm("INICIAR-COM-LINK.bat");
  check("2.26.0 (1) settings carregam sem TDZ de tema",
    app.includes("return validThemeIds().includes(value)") &&
    normalizeSettings({ nick: "Rafael", theme: "menta", inputVol: 42 },
      { nick: "", theme: "onix", inputVol: 100 }).nick === "Rafael" &&
    normalizeSettings({ theme: "menta" }, { theme: "onix" }).theme === "menta");
  check("2.26.0 (29) fold ss/ae/oe e destaque sem acento",
    foldText("Straße Æsop Œuvre") === "strasse aesop oeuvre" &&
    highlightSnippet("vamos de ação hoje", "acao").includes("<mark>ação</mark>") &&
    highlightSnippet("die Straße ist lang", "strasse").includes("<mark>Straße</mark>"));
  check("2.26.0 (30) cutText nao parte emoji",
    cutText("a".repeat(89) + "🔥🔥", 90) === "a".repeat(89) &&
    cutText("👨‍👩‍👧família", 8) === "👨‍👩‍👧");
  check("2.26.0 (31) markdown triplo/escape/citacao",
    formatContent("***a***") === "<b><i>a</i></b>" &&
    formatContent("\\*nao italico\\*") === "*nao italico*" &&
    formatContent("antes\n> citacao").includes('<blockquote class="md-quote">citacao</blockquote>') &&
    formatContent("C:\\Users\\rafa") === "C:\\Users\\rafa");
  check("2.26.0 (32) safeMediaUrl IPv6/decimal/octal",
    safeMediaUrl("http://[2606:4700:4700::1111]/a.png", "image").startsWith("https://") &&
    safeMediaUrl("http://[::1]/a.png", "image").startsWith("http://") &&
    safeMediaUrl("http://0177.0.0.1/a.png", "image").startsWith("http://") &&
    safeMediaUrl("http://010.0.0.1/a.png", "image").startsWith("https://") &&
    safeMediaUrl("http://2130706433/a.png", "image").startsWith("http://"));
  check("2.26.0 (28) estado de voz em texto p/ leitor de tela",
    voiceStateLabel({ muted: true, camera: true }) === "microfone mutado, câmera ligada" &&
    app.includes('aria-label="Opções de ${escapeHtml(u.name)}'));
  check("2.26.0 (33/39) slider toque, inputmode, Enter dono",
    app.includes('data-unit="%" aria-valuetext=') &&
    app.includes('inputmode="numeric" min="0" max="99"') &&
    app.includes('$("login-form")?.addEventListener("submit"') &&
    css.includes('input[type="range"] {\n    min-height: 44px;'));
  check("2.26.0 (17/18) contraste offline e link mencionado",
    css.includes(".member.offline .m-activity { color: var(--text); }") &&
    css.includes('[data-theme="escuro"] .msg.mentioned .msg-content a { color: #66ccff; }') &&
    css.includes('[data-theme="cinza"] .msg.mentioned .msg-content a { color: #bde6ff; }'));
  check("2.26.0 (3/4/20/21/25) servidor revogacao/welcome/registro/hash",
    main.includes("dono_epoch") && main.includes("hello_pin_hash") &&
    main.includes("strip_welcome_invisible_channels") &&
    main.includes("owner_log_for_viewer") && main.includes("HashIpWaitGuard"));
  check("2.26.0 (19) assets fingerprint immutable",
    main.includes("immutable") && main.includes("/assets/"));
  check("2.26.0 (2) preparar URL sem espaco antes do pipe",
    prep.includes("echo !REPO_URL!| findstr /R"));
  check("2.26.0 (7/10/41) publicar pushurls, conf seguro, dependabot",
    pub.includes('"remote", "get-url", "--push", "--all", "origin"') &&
    pub.includes("j.app.withGlobalTauri = false;") &&
    // pos-2.36.0 item 1: downgrade MANUAL liberado no bundle,
    // automatico barrado no updater (campos homonimos).
    pub.includes("win.allowDowngrades = true;") &&
    pub.includes("j.plugins.updater.allowDowngrades = false;") &&
    pub.includes('installMode: "currentUser"') &&
    pub.includes(".github/dependabot.yml"));
  check("2.26.0 (8/38) compose proxy pinado e caddy sem esperar healthy",
    compose.includes('FST_TRUSTED_PROXY_IPS: "172.31.240.3/32"') &&
    compose.includes("condition: service_started") &&
    docker.includes("EXPOSE ${FST_PORT}") && !docker.includes("CMD-SHELL"));
  check("2.26.0 (5/9/36/37) workflow lint/coturn/verify-tag/docs",
    wf.includes("--verify-tag") && wf.includes("coturn-flags:") &&
    !wf.includes("continue-on-error: true") &&
    // pos-2.29 (32): docs no pulo do preparar, nao paths-ignore
    wf.includes("grep -Ev '^(link-atual\\.txt|.*\\.md|\\.github/dependabot\\.yml)$'") &&
    !wf.includes('"**/*.md"') &&
    !wf.includes("docker compose up") && !wf.includes("[int]$Matches") &&
    wf.includes("LASTEXITCODE"));
  // Pos-2.35.2 item 4: timeout do builder virou 60s (so cobre
  // o check); os 600s foram p/ o download do Update
  // (from_secs(600) sem .timeout() do builder).
  check("2.26.0 (12/13/14/39) desktop timeout/download/mouse/strip",
    desk.includes(".timeout(std::time::Duration::from_secs(60))") &&
    desk.includes("Some(std::time::Duration::from_secs(600))") &&
    desk.includes("info.flags & 0x3 != 0") && desk.includes('"CONIN$"') &&
    desk.includes('"appref-ms"') && deskCargo.includes("strip = true"));
  check("2.26.0 (15/16) lancador vigia e instalador ip/firewall",
    inst.includes("ipv4_publico_valido") && inst.includes("DOCKER-USER") &&
    link.includes("fst-vigia-heartbeat-!LOG_SUFIXO!.txt") &&
    // 2.31.1: lancamento direto -IniciarVigia (sem
    // Start-Process -ArgumentList), subida e definitivo
    (link.match(/-Porta "%PORTA%"/g) || []).length >= 1 && // 2.40.16: lancador unico
    link.includes('set "LV_SUBIDA_ARG=-Subida"'));
}

// Pós-2.26.0 cliente: itens 3,4,5,16,17,18,19,20,21,28,29,30
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const app=norm("web/app.js"), css=norm("web/style.css"),
    html=norm("web/index.html"), manifest=norm("web/manifest.webmanifest");
  check("pos-2.26 cliente (3) PIN lembrado por apelido",
    savedPinFor(normalizeSavedPins(null, "segredo", "Rafael"), "rafael") === "segredo" &&
    savedPinFor(normalizeSavedPins(null, "segredo", ""), "rafael") === "" &&
    savedPinFor(withSavedPin({ rafael: "a" }, "Bia", "b"), "rafael") === "a" &&
    savedPinFor(withSavedPin({ rafael: "a" }, "Rafael", ""), "rafael") === "" &&
    app.includes('storeSavedPin(plan.nick, plan.pin)') &&
    app.includes('state.pinCode = savedPinFor(savedPins, newNick)') &&
    !app.includes('fstStorage.setItem("fst-pin",'));
  check("pos-2.26 cliente (4) RNNoise fallback reaplica supressao comum",
    app.includes("reapplyCommonNoiseSuppression(") &&
    app.includes("onFallback ? onFallback()") &&
    app.includes("seguindo sem supressão de ruído"));
  check("pos-2.26 cliente (5) busca de canal declara escopo",
    app.includes("Buscar nas mensagens carregadas") &&
    app.includes("search-scope") &&
    !app.includes("Busca nas mensagens guardadas deste canal") &&
    html.includes("Buscar nas mensagens já carregadas deste canal"));
  check("pos-2.26 cliente (16) rascunho na posicao do template DM/canal",
    app.includes('row.querySelector(".dm-info > .dm-name")') &&
    app.includes('primary.querySelector(":scope > .badge")') &&
    !app.includes('":scope > .dm-info > .dm-name"'));
  check("pos-2.26 cliente (17) aria-current/labels/iframe title",
    app.includes('aria-current="page"') &&
    app.includes('aria-label="Desafixar mensagem de') &&
    app.includes('frame.title = "Player do YouTube juntos"') &&
    html.includes('aria-current="page"'));
  check("pos-2.26 cliente (18) selos Chat/fixadas teto 99+",
    app.includes("badge.textContent = unreadBadgeLabel(layout.chatUnread)") &&
    app.includes("badge.textContent = unreadBadgeLabel(n)") &&
    unreadBadgeLabel(150) === "99+");
  check("pos-2.26 cliente (19) textos nao envelhecem admin/compositor/vazio",
    app.includes("dados de ${snapTime}") &&
    !app.includes("· atualizado agora") &&
    app.includes("function syncDestHeader()") &&
    app.includes("syncDestHeader(); // (19)"));
  check("pos-2.26 cliente (20) cabecalho <=380 toque sem roubar vizinho",
    css.includes("@media (max-width: 380px) {\n  #chat-header .head-btn { width: 38px; height: 40px; }") &&
    css.includes("width: calc(100% + 2px); height: max(100%, 44px);"));
  check("pos-2.26 cliente (21) reduzir animacoes congela GIF/WebP",
    isAnimatedImageName("foto.GIF?x=1") && isAnimatedImageName("/u/a.webp") &&
    !isAnimatedImageName("foto.png") &&
    app.includes("function freezeAnimatedImage(img)") &&
    app.includes("data-animated-src"));
  check("pos-2.26 cliente (28) slider grava com debounce",
    app.includes("function saveSettingsDebounced()") &&
    app.includes("flushSettingsSave();") &&
    !app.includes("sliderSaveTimer"));
  check("pos-2.26 cliente (29) selo da gaveta coalescido",
    app.includes("function scheduleDrawerBadge()") &&
    app.includes("scheduleDrawerBadge();\n}"));
  check("pos-2.26 cliente (30) manifest seguro sem screenshot fabricado",
    manifest.includes('"shortcuts"') &&
    manifest.includes('"display_override"') &&
    !manifest.includes('"screenshots"') &&
    !html.includes('rel="preload" href="style.css"') &&
    html.includes('<template id="tpl-settings-modal">') &&
    html.includes('<template id="tpl-admin-modal">'));
}

// pos-2.26.0 desktop/scripts/infra (6/7/8/22/23/24/25/26/27/34)
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const pub=norm("PUBLICAR-VERSAO.mjs"), inst=norm("instalar-na-nuvem.sh"),
    iniciar=norm("INICIAR.bat"), linkBat=norm("INICIAR-COM-LINK.bat"),
    linkSh=norm("iniciar-com-link.sh"), vigia=norm("PUBLICAR-LINK.ps1"),
    desk=norm("desktop/src-tauri/src/main.rs"), deskJs=norm("desktop/src/main.js"),
    dep=norm(".github/dependabot.yml"), wf=norm(".github/workflows/publicar-app.yml"),
    gitign=norm(".gitignore"), readme=norm("README.md"),
    conf=norm("desktop/src-tauri/tauri.conf.json"),
    cap=norm("desktop/src-tauri/capabilities/default.json"),
    buildRs=norm("desktop/src-tauri/build.rs");
  const arvore=pub.slice(pub.indexOf("for (const entrada of arvore"));
  check("pos-2.26 (6) guardas symlink/gitlink sem TDZ, arquivo+commit",
    arvore.indexOf("const rel = entrada.slice(tab + 1);") <
      arvore.indexOf('meta[0] === "120000"') &&
    arvore.includes("em commit ${commit.slice(0, 8)} (link "));
  check("pos-2.26 (7) .env aspas duplas do instalador valida na rodada seguinte",
    inst.includes("aspas duplas com") &&
    inst.includes('valor_senha="$(aparar_bordas "${linha_senha#*=}")"'));
  check("pos-2.26 (8) senha .bat sem delayed expansion na captura",
    iniciar.includes("call :ler_senha_lan") &&
    linkBat.includes("call :ler_senha_dono") &&
    iniciar.includes("setlocal DisableDelayedExpansion") &&
    linkBat.includes("setlocal DisableDelayedExpansion") &&
    iniciar.includes('endlocal & set "SENHA_TMP=%SENHA_TMP%"') &&
    linkBat.includes('endlocal & set "DONO_TMP=%DONO_TMP%"'));
  check("pos-2.26 (22) dependabot minor/patch agrupado, major isolado/familia",
    dep.includes("actions-minor-patch") &&
    dep.includes("desktop-tauri-major") &&
    dep.includes("servidor-axum-major") &&
    dep.includes("open-pull-requests-limit: 5") &&
    !dep.includes("patterns: [\"*\"]\n  - package-ecosystem"));
  check("pos-2.26 (23) desktop prova https, caminho colado, Esc/Del atalho",
    desk.includes("servidor salvo https: tela local prova") &&
    deskJs.includes("return parsed.origin;") &&
    deskJs.includes("semModificador") &&
    deskJs.includes('capturingField === "ptt_shortcut"'));
  check("pos-2.26 (24) vigia StartTime com try/catch",
    vigia.includes("function CriadoTicks") &&
    vigia.includes("try { return \"$($Proc.StartTime.Ticks)\" } catch") &&
    linkBat.includes("try { (Get-Process -Id !SERVIDOR_PID!") &&
    linkBat.includes("$ticks -eq ''"));
  check("pos-2.26 (25) coturn.conf.tmp ignorado e logs com teto",
    gitign.includes("coturn.conf.tmp.*") &&
    inst.includes("coturn.conf.tmp.*") &&
    linkBat.includes("Get-ChildItem 'ferramentas'") &&
    linkSh.includes("-mmin +10080"));
  check("pos-2.26 (26) README mouse global/senha/localhost certos",
    !readme.includes("botão do mouse global não é suportado") &&
    readme.includes("(6 palavras + número de 4 dígitos)") &&
    readme.includes("cloudflared tunnel --url http://127.0.0.1:3000"));
  check("pos-2.26 (27) assetProtocol desligado na migracao e no conf",
    pub.includes("j.app.security.assetProtocol = { enable: false, scope: [] };") &&
    pub.includes("delete j.app.security.capabilities;") &&
    conf.includes('"assetProtocol"') && conf.includes('"enable": false'));
  const passoDesktop=wf.slice(wf.indexOf("- name: Testar o app de PC"));
  check("pos-2.26 (34) CI cargo desktop condicional, timeouts, docs PR, sem open_config",
    passoDesktop.slice(0,300).includes("if: needs.preparar.outputs.bundle == 'true'") &&
    (wf.match(/timeout-minutes:/g)||[]).length >= 25 &&
    // pos-2.29 (32): docs PR pulam pelo preparar, sem
    // paths-ignore (que tambem pulava tag manual)
    !wf.includes("\n    paths-ignore:") &&
    wf.includes("Push/PR so de link-atual.txt/docs/dependabot.yml: suite pulada") &&
    !wf.includes("docker compose up") &&
    !desk.includes("fn open_config(") &&
    !buildRs.includes('"open_config"') &&
    !cap.includes("allow-open-config") &&
    desk.includes("fn open_config_window"));
}

// Tela inicial do app de PC: carregando proprio (logo + procurando/
// conectando), configuracao so em falha de verdade ou pedido explicito
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const html=norm("desktop/src/index.html"), css=norm("desktop/src/style.css"),
    js=norm("desktop/src/main.js");
  check("desktop carregando: tela propria antes da config, config nasce escondida",
    html.indexOf('id="tela-carregando"') > -1 &&
    html.indexOf('id="tela-carregando"') < html.indexOf('id="tela-config"') &&
    html.includes('<main id="tela-config" hidden>') &&
    html.includes('src="logo.png"') &&
    html.includes('id="carregando-estado" role="status"') &&
    html.includes('id="carregando-detalhe"') &&
    html.includes('class="spinner"') &&
    html.includes('id="btn-abrir-config"') &&
    html.includes('id="btn-voltar-carregando"'));
  check("desktop carregando: logo embutida e a mesma do servidor (256px)",
    fs.readFileSync(path.join(dir,"desktop/src/logo.png"))
      .equals(fs.readFileSync(path.join(dir,"web/logo.png"))) &&
    // sem isto a allowlist barrava o logo.png na publicacao
    norm("PUBLICAR-VERSAO.mjs")
      .includes("/^desktop\\/src\\/[A-Za-z0-9._-]+\\.(html|js|css|png)$/"));
  check("desktop carregando: css spinner/reduced-motion/hidden/discreto",
    css.includes("[hidden] { display: none !important; }") &&
    css.includes("@keyframes girar") &&
    css.includes("prefers-reduced-motion") &&
    css.includes("button.link-discreto"));
  // Pos-2.35.2 item 13: troca de tela gerencia foco (carga
  // inicial sem roubar foco: { foco: false }).
  check("desktop carregando: principal carrega, janela config abre config",
    js.includes('rotuloJanela() === "main"') &&
    js.includes("if (janelaPrincipal()) mostrarCarregando({ foco: false });") &&
    js.includes("else mostrarConfig({ foco: false });") &&
    // ligado na carga do script, nao so no init/get_config
    js.indexOf("ligarTelas();") < js.indexOf("async function init()") &&
    js.includes('$("btn-abrir-config").addEventListener("click", () => mostrarConfig())') &&
    js.includes("() => mostrarCarregando())"));
  check("desktop carregando: config so apos falha repetida, uma vez so",
    js.includes("const BUSCA_TENTATIVAS_ATE_CONFIG = 4;") &&
    js.includes("tentativa < BUSCA_TENTATIVAS_ATE_CONFIG") &&
    js.includes("falhaJaRevelouConfig = true;") &&
    (js.match(/revelarConfigSeBuscaFalhou\(tentativa\)/g)||[]).length >= 4 &&
    js.includes("initTentativas >= 3"));
  check("desktop carregando: status espelhado com titulo claro",
    js.includes('$("carregando-detalhe")') &&
    js.includes('"Conectando ao servidor…"') &&
    js.includes('"Procurando o servidor salvo…"') &&
    js.includes('"Ainda procurando o servidor…"'));
  check("desktop carregando: busca/prova/manual/atalhos preservados",
    js.includes("detectarLinkAtual()") &&
    js.includes("servidorResponde(link)") &&
    js.includes('invoke("connect", { url: link })') &&
    js.includes("retomarBuscaLink") &&
    js.includes("reprovarServidorFixo(1)") &&
    js.includes("return parsed.origin;") &&
    js.includes('url.startsWith("https://") && !(await servidorResponde(url))') &&
    html.includes('data-field="ptt_shortcut"') &&
    html.includes('data-field="ptt_mouse"'));
}

// Pos-2.26.0: YouTube juntos + transmissao no desktop — campo/fila
// visiveis com video tocando (focado ou nao), palco sem sobreposicao
// e focar/expandir o YouTube direto com transmissao ativa.
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const cssYt = norm("web/style.css"), appYt = norm("web/app.js"),
    htmlYt = norm("web/index.html");
  const sideNone = cssYt.lastIndexOf(
    "#stage-body.focus-tile #yt-side { display: none; }");
  const sideFlex = cssYt.lastIndexOf(
    "#stage-body.focus-tile #yt-panel:not(.yt-compact) #yt-side");
  check("pos-2.26 yt desktop: lateral visivel focado/quadro, vence o display none",
    sideFlex > sideNone && sideNone > -1 &&
    cssYt.includes("#yt-panel:not(.yt-compact) #yt-side {\n  display: flex; flex-direction: column;") &&
    cssYt.includes("#stage-body.focus-yt #yt-panel:not(.yt-compact) #yt-side,"));
  check("pos-2.26 yt desktop: campo/botoes fixos, fila rola sozinha",
    cssYt.includes("#yt-panel:not(.yt-compact) #yt-add { flex: none; }") &&
    cssYt.includes("#yt-panel:not(.yt-compact) #yt-queue {") &&
    cssYt.includes("overflow-y: auto; overscroll-behavior: contain;") &&
    htmlYt.includes('id="yt-url"') &&
    htmlYt.includes('id="yt-play-now">Tocar agora') &&
    htmlYt.includes('id="yt-enqueue">+ Fila') &&
    htmlYt.includes('id="yt-queue"'));
  check("pos-2.26 yt desktop: alturas minimas e faixas focadas utilizaveis",
    cssYt.includes("@media (min-width: 901px) {") &&
    cssYt.includes("flex: 0 0 208px; min-height: 208px;") &&
    cssYt.includes("flex: 0 0 312px; min-height: 312px;") &&
    cssYt.includes("min-height: 248px;") &&
    cssYt.includes("min-height: 336px;") &&
    cssYt.includes("#yt-player-wrap { min-height: 160px; }"));
  check("pos-2.26 palco: grade contida com rolagem, sem vazar sobre o yt",
    cssYt.includes("#voice-stage {\n  position: relative; z-index: 0;\n  overflow: hidden;") &&
    cssYt.includes("#yt-panel { position: relative; z-index: 1;") &&
    cssYt.includes("grid-auto-rows: minmax(132px, 1fr);") &&
    cssYt.includes("grid-template-rows: minmax(168px, 1fr) 108px;") &&
    cssYt.includes("#stage-body {\n  overflow-y: auto; overflow-x: hidden;") &&
    cssYt.includes("grid-auto-flow: column;") &&
    cssYt.includes("grid-auto-columns: minmax(176px, 232px);"));
  check("pos-2.26 yt foco direto: botao com estado e clique no cabecalho",
    appYt.includes('$("yt-focus").addEventListener("click", () =>\n    setFocused(layout.focusedKey === "yt" ? null : "yt"));') &&
    appYt.includes('$("yt-head").addEventListener("click", (e) => {') &&
    appYt.includes('if (e.target.closest("button, input, label, a, select")) return;') &&
    appYt.includes('ytFocusBtn.setAttribute("aria-pressed", ytFocused ? "true" : "false");') &&
    appYt.includes('ytFocusBtn.classList.toggle("on", ytFocused);') &&
    htmlYt.includes('id="yt-focus"') &&
    htmlYt.includes('aria-pressed="false"') &&
    htmlYt.includes('id="yt-head" title="Clique para focar o YouTube'));
  check("pos-2.26 yt voltar: Esc, quadro expandido e botao desfocar",
    appYt.includes("if (layout.focusedKey) setFocused(null);") &&
    appYt.includes("setFocused(layout.focusedKey === el.dataset.key ? null : el.dataset.key);") &&
    appYt.includes('$("btn-unfocus").addEventListener("click", () => setFocused(null));'));
  check("pos-2.26 yt preservado: pausa/espaco/overlay/volume/fechar local",
    appYt.includes('$("yt-playpause").addEventListener("click", toggleYtPlayPause);') &&
    appYt.includes("ytSpaceShouldToggle({") &&
    appYt.includes("if (ps === 1 || ps === 3) { toggleYtPlayPause(); return; }") &&
    appYt.includes('$("yt-volume").addEventListener("input", onYtVolume);') &&
    appYt.includes('$("yt-close").addEventListener("click", () => {') &&
    appYt.includes("destroyLocalYtPlayer();"));
}


// --- pós-2.27.0 cliente ---
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const appC = norm("web/app.js"), htmlC = norm("web/index.html"),
    cssC = norm("web/style.css"), swC = norm("web/sw.js");
  // toast: importante não some atrás de comum, repetido não duplica
  check("pos-2.27 toast importante por prazo/icone",
    toastIsImportant("oi", 9000) && toastIsImportant("⚠️ cuidado", 3000) &&
    !toastIsImportant("Texto copiado.", 4200));
  const q1 = toastEnqueue([{ msg: "a" }, { msg: "b" }],
    { msg: "c", important: true });
  check("pos-2.27 toast importante fura fila de comuns",
    q1.map((x) => x.msg).join(",") === "c,a,b");
  check("pos-2.27 toast repetido nao enfileira",
    toastEnqueue(q1, { msg: "a" }).length === 3);
  check("pos-2.27 toast fila tem teto, comum velho sai",
    toastEnqueue([{ msg: "1" }, { msg: "2" }, { msg: "3" }, { msg: "4" }],
      { msg: "5", important: true }).map((x) => x.msg).join(",") ===
      "5,2,3,4");
  check("pos-2.27 toast fila no app (advance/preempt)",
    appC.includes("function advanceToastQueue()") &&
    appC.includes("toastQueue = toastEnqueue(toastQueue, item)"));
  // datas por calendario local, invalido nao quebra
  const noon = new Date(2026, 11, 22, 12).getTime();
  check("pos-2.27 data hoje/ontem/invalida",
    dateDividerKind(noon - 3600000, noon) === "hoje" &&
    dateDividerKind(new Date(2026, 11, 21, 23, 59).getTime(), noon) ===
      "ontem" &&
    dateDividerKind(0, noon) === "invalida" &&
    dateDividerKind("x", noon) === "invalida" &&
    calendarDayDiff(new Date(2026, 0, 1).getTime(),
      new Date(2026, 0, 3).getTime()) === 2);
  check("pos-2.27 formatTime invalido nao vira Invalid Date",
    appC.includes('return "--:--"') &&
    appC.includes('"data desconhecida"'));
  // teclado celular
  check("pos-2.27 teclado inset so acima de 80px",
    keyboardInsetPx(800, 500, 0) === 300 &&
    keyboardInsetPx(800, 760, 0) === 0 &&
    keyboardInsetPx(800, 500, 20) === 280);
  check("pos-2.27 visualViewport ligado ao --kb-inset",
    appC.includes("window.visualViewport") &&
    appC.includes('"--kb-inset"') &&
    cssC.includes("height: calc(100dvh - var(--kb-inset))"));
  // imagem reserva
  check("pos-2.27 imagem reserva plano",
    imageFallbackPlan({ avatarInitial: "R" }, "x") === "inicial" &&
    imageFallbackPlan({ imgFallbackSrc: "logo.png" }, "http://a/b.png") ===
      "reserva" &&
    imageFallbackPlan({ imgRemove: "1" }, "x") === "remover" &&
    imageFallbackPlan({}, "/uploads/1.png") === "tentar-upload" &&
    // 2.40.3: foto do rodape em /uploads/ tenta de novo apos o
    // cookie de sessao antes de virar inicial (welcome desenha
    // antes da troca assincrona terminar)
    imageFallbackPlan({ avatarInitial: "R" }, "/uploads/foto.png") ===
      "tentar-upload" &&
    imageFallbackPlan(
      { avatarInitial: "R", fstUploadRetry: "1" }, "/uploads/foto.png") ===
      "inicial" &&
    imageFallbackPlan({ imgRemove: "1" }, "/uploads/banner.png") ===
      "tentar-upload" &&
    imageFallbackPlan({}, "https://x/y.png") === "ocultar" &&
    cssC.includes(".img-broken { visibility: hidden; }"));
  // confirm proprio, sem confirm nativo
  check("pos-2.27 confirm destrutivo foca cancelar",
    confirmDialogPlan("Apagar o canal?").danger &&
    confirmDialogPlan("Apagar o canal?").focusCancel &&
    !confirmDialogPlan("Tornar publico?").danger);
  check("pos-2.27 sem confirm() nativo, modal proprio",
    !/[^a-zA-Z]confirm\(/.test(appC.replace(/askConfirm\(/g, "")) &&
    appC.includes("function askConfirm(text, opts = {})") &&
    htmlC.includes('id="confirm-modal"') &&
    htmlC.includes('role="alertdialog"'));
  // login form + PIN nao e one-time-code
  check("pos-2.27 login form e PIN sem current-password (pos-2.28 38)",
    htmlC.includes('<form id="login-form"') &&
    htmlC.includes('id="nick-save" type="submit"') &&
    !htmlC.includes("one-time-code") &&
    /id="pin-input"[^>]*autocomplete="off"/.test(htmlC) &&
    appC.includes('$("login-form")?.addEventListener("submit"'));
  // flush ao ocultar + abertura paralela
  check("pos-2.27 flush visibilitychange/pagehide",
    appC.includes('window.addEventListener("pagehide", flushLocalState)') &&
    appC.includes("if (document.hidden) flushLocalState()"));
  check("pos-2.27 abertura paralela config/WS",
    appC.indexOf("connect();\n  loadConfig()") > -1);
  // reconstrucao por assinatura
  check("pos-2.27 assinatura de render estavel e sensivel",
    renderSignature("<div>a</div>") === renderSignature("<div>a</div>") &&
    renderSignature("<div>a</div>") !== renderSignature("<div>b</div>") &&
    appC.includes("wrap._fstRenderSig === sig") &&
    appC.includes("function setInnerHtmlIfChanged"));
  // noscript/meta/splash
  check("pos-2.27 noscript meta splash",
    htmlC.includes("<noscript>") &&
    htmlC.includes('name="description"') &&
    htmlC.includes('id="boot-splash"') &&
    appC.includes("hideBootSplash") &&
    cssC.includes("#boot-splash"));
  // aria
  check("pos-2.27 aria combobox/log/tabpanel",
    htmlC.includes('aria-haspopup="listbox"') &&
    htmlC.includes('role="log" aria-live="off"') &&
    appC.includes("aria-posinset") &&
    !appC.includes('painel.setAttribute("aria-label", rotulo)'));
  // editor 16px + toque + tokens + content-visibility
  check("pos-2.27 editor 16px toque tokens content-visibility",
    cssC.includes("--font-editor: 16px") &&
    cssC.includes("font-size: var(--font-editor)") &&
    cssC.includes("--touch-target: 44px") &&
    cssC.includes("content-visibility: auto") &&
    cssC.includes(".btn-primary, .btn-secondary, .btn-danger"));
  // SW offline safe-area e cache so do FST
  check("pos-2.27 SW offline safe-area/cache fst-",
    swC.includes("viewport-fit=cover") &&
    swC.includes("env(safe-area-inset-top") &&
    swC.includes('k.startsWith("fst-")'));
  // varreduras por tecla com saida barata
  check("pos-2.27 tecla sem varredura desnecessaria",
    appC.includes('if (e.code !== "Space" || e.repeat) return;') &&
    appC.includes("e.code !== settings.muteCode"));
}


// pos-2.27.0 desktop/scripts/infra (11/12/18/19/21/22/23/24/32)
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const linkSh=norm("iniciar-com-link.sh"), iniciarSh=norm("iniciar.sh"),
    nuvem=norm("instalar-na-nuvem.sh"), pub=norm("PUBLICAR-VERSAO.mjs"),
    desk=norm("desktop/src-tauri/src/main.rs"),
    iniciarBat=norm("INICIAR.bat"), linkBat=norm("INICIAR-COM-LINK.bat"),
    prepararBat=norm("PREPARAR-GITHUB.bat"),
    publicarBat=norm("PUBLICAR-ATUALIZACAO.bat"),
    compilarBat=norm("desktop/COMPILAR-APP.bat"),
    wf=norm(".github/workflows/publicar-app.yml"),
    dockerfile=norm("Dockerfile"), compose=norm("docker-compose.yml"),
    gitign=norm(".gitignore");
  check("pos-2.27 (11) link .sh limpeza com retry em toda saida",
    (linkSh.match(/limpar_link_com_retry/g)||[]).length >= 5 &&
    linkSh.includes('limpar_link_com_retry "${link:-$link_anterior}"') &&
    linkSh.includes("trap 'interrompida=1' INT TERM HUP") &&
    linkSh.includes('sleep "$dormir" &') &&
    linkSh.includes('wait "$pid_dormir"'));
  check("pos-2.27 (12) retomada confere/regrava lockfiles",
    pub.includes("function versoesCompletas") &&
    pub.includes("v.pkgLock === versao") &&
    pub.includes("v.cargoLock === versao") &&
    pub.includes("v.cargoAppLock === versao") &&
    pub.includes("desktop/package-lock.json nao encontrado") &&
    pub.includes("if (!versoesCompletas(versoesArquivos(), versao))"));
  check("pos-2.27 (18) probe Rust guarda single-flight e comentario honesto",
    desk.includes("static PROBE_EM_ANDAMENTO") &&
    desk.includes("fn servidor_responde_com_guarda") &&
    desk.includes("static CONNECT_EM_ANDAMENTO") &&
    desk.includes("fn resposta_health_ok") &&
    desk.includes("health exato legivel OU") &&
    !desk.includes("já conferiu /api/health + ícones"));
  check("pos-2.27 (19) janela nasce na area visivel (work area, clamp)",
    desk.includes("fn posicao_janela_visivel") &&
    desk.includes("m.work_area()") &&
    desk.includes("janela_posicao_cabe_na_area_visivel_19") &&
    !desk.includes("x >= mx - 100.0"));
  // 2.40.0 itens 1/2: sem RegisterHotKey nao ha desregistrar
  // nem tecla sequestrada; hook observador sempre passa adiante.
  check("pos-2.27 (21) atalho sem sequestro, hook observador",
    !desk.includes("RegisterHotKey(") &&
    !desk.includes("tauri_plugin_global_shortcut::") &&
    desk.includes("WH_KEYBOARD_LL") &&
    desk.includes("CallNextHookEx"));
  check("pos-2.27 (22) set /p limpa a variavel antes de ler",
    prepararBat.indexOf('set "REPO_URL="') <
      prepararBat.indexOf('set /p "REPO_URL=') &&
    prepararBat.indexOf('set "EMAIL="') <
      prepararBat.indexOf('set /p "EMAIL=') &&
    publicarBat.indexOf('set "VERSAO="') <
      publicarBat.indexOf('set /p "VERSAO=') &&
    publicarBat.includes('set "CONFIRMA="') &&
    compilarBat.includes('set "CONTINUA_ARQ="') &&
    compilarBat.includes('set "CONTINUA="'));
  check("pos-2.27 (23) PREPARAR confere pushurls antes de apagar remote",
    prepararBat.indexOf("Pushurls conferidas ANTES de apagar") > -1 &&
    prepararBat.indexOf("Pushurls conferidas ANTES de apagar") <
      prepararBat.indexOf("git remote remove origin") &&
    prepararBat.includes("Nada foi apagado nem enviado"));
  check("pos-2.27 (24) nuvem hairpin nao derruba e build so com mudanca",
    nuvem.includes('--resolve "$DOMAIN:443:127.0.0.1"') &&
    nuvem.includes("hairpin da nuvem") &&
    nuvem.includes("NAO provei o acesso de fora") &&
    nuvem.includes('carimbo_build=".fst-nuvem-build.sha256"') &&
    nuvem.includes("subindo sem recompilar") &&
    gitign.includes(".fst-nuvem-build.sha256"));
  const passos=(wf.match(/^      - (name:|uses:)/gm)||[]).length;
  const timeouts=(wf.match(/^        timeout-minutes:/gm)||[]).length;
  check("pos-2.27 (32) CI timeout em todo passo e flags coturn com fronteira",
    passos > 0 && timeouts >= passos &&
    wf.includes("timeout 300 docker pull") &&
    wf.includes("(?<![a-z0-9-])") &&
    wf.includes("(?![a-z0-9-])") &&
    !wf.includes("grep -oE '\"--[a-z]"));
  check("pos-2.27 (32) repo caixa, sem flag de teste no publicador",
    pub.includes("a.toLowerCase() === esperado(dono, repo).toLowerCase()") &&
    pub.includes("urlsEsperadas") &&
    !pub.includes("remote-local-teste") &&
    !pub.includes("remoteLocalTeste"));
  check("pos-2.27 (32) health .bat exato e senha curta avisada",
    iniciarBat.includes("-ceq") &&
    linkBat.includes("HEALTH_TMP.Trim() -ceq") &&
    !linkBat.includes('findstr /R "status.:.ok"') &&
    iniciarBat.includes("A senha do servidor tem menos de 12") &&
    iniciarBat.includes("A senha de DONO tem menos de 12") &&
    iniciarSh.includes("A senha de DONO tem menos de 12") &&
    nuvem.includes("FST_SENHA do .env tem menos de 12"));
  check("pos-2.27 (32) apt lock/locale e curl sem proxy local/metadata",
    nuvem.includes("DPkg::Lock::Timeout=300") &&
    nuvem.includes("LC_ALL=C apt-cache policy") &&
    nuvem.includes("apt_get() {") &&
    !nuvem.includes("sudo apt-get -o Acquire") &&
    linkSh.includes("--noproxy '*'") &&
    iniciarSh.includes("--noproxy '*'") &&
    nuvem.includes("Authorization: Bearer Oracle") &&
    (nuvem.match(/--noproxy/g)||[]).length >= 4 &&
    iniciarBat.includes("--noproxy '*'") &&
    linkBat.includes('--noproxy "*"') &&
    dockerfile.includes("--noproxy '*'") &&
    compose.includes("--noproxy '*'") &&
    dockerfile.includes("DEBIAN_FRONTEND=noninteractive"));
}


// pos-2.28.0 cliente web (6/7/8/9/10/11/36/37/38/39)
{
  const norm228 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app228 = norm228("web/app.js"), html228 = norm228("web/index.html"),
    css228 = norm228("web/style.css");
  // (6) menu/emoji pelo teclado: ancora no focado, foco entra
  check("pos-2.28 (6) menu teclado ancora no focado e foca item",
    app228.includes("function anchoredPoint(x, y, preferAbove = false)") &&
    app228.includes("const anchor = anchoredPoint(x, y);") &&
    app228.includes("(opts.focusFirst || keyboardOpen)") &&
    app228.includes("const anchor = anchoredPoint(x, y, true);") &&
    app228.includes("% focusables.length;"));
  // (7) live regions: contador/busca/historico nao anunciam demais
  check("pos-2.28 (7) live regions resumidas",
    html228.includes('id="conn-status" class="conn-off" aria-live="off"') &&
    !html228.includes('id="search-panel" class="head-panel hidden" role="dialog" aria-label="Resultados da busca" aria-live') &&
    html228.includes('id="messages" role="log" aria-live="off"') &&
    app228.includes("function announceNewMessage(author)") &&
    app228.includes('" novas mensagens. Última de "'));
  // (8) aria-label seguro: extrai e roda as funcoes puras novas
  const fnStart = app228.indexOf("function spoilerSafeText(text)");
  const fnEnd = app228.indexOf("// Fronteira de grafema", fnStart);
  const labelApi = new Function(
    "function cutText(t, m) { return String(t).slice(0, m); }\n" +
    app228.slice(fnStart, fnEnd) +
    "\nreturn { spoilerSafeText, messageAriaLabel };")();
  const rotulo = labelApi.messageAriaLabel(
    { content: "oi ||segredo|| tchau", edited: true,
      attachment: { kind: "image", name: "foto.png" },
      reply_to: { author: "Ana" } },
    "Ze", [{ emoji: "👍", users: ["a", "b"] }], { pinned: true });
  check("pos-2.28 (8) rotulo sem spoiler, com anexo/reacao",
    fnStart > -1 && !rotulo.includes("segredo") &&
    rotulo.includes("spoiler oculto") &&
    rotulo.includes("com anexo (imagem: foto.png)") &&
    rotulo.includes("2 reações") && rotulo.includes("fixada") &&
    labelApi.spoilerSafeText("a ||sem fechar") === "a spoiler oculto" &&
    app228.includes("messageAriaLabel(m, author, shownReactions"));
  // (9) confirm destrutivo com --red-strong
  check("pos-2.28 (9) btn-danger red-strong",
    css228.includes("background: var(--red-strong, var(--red)); color: #fff;"));
  // (10) yt-focus um tooltip so
  check("pos-2.28 (10) yt-focus sem title junto do data-tip",
    !html228.includes('id="yt-focus" title=') &&
    app228.includes('ytFocusBtn.removeAttribute("title");') &&
    !app228.includes("ytFocusBtn.title ="));
  // (11) motivo visivel: aria-disabled focavel + nota + guarda
  check("pos-2.28 (11) motivo de desabilitado acessivel",
    app228.includes('btn.setAttribute("aria-disabled", allowed ? "false" : "true");') &&
    app228.includes("Sem permissão para anexar arquivos neste canal.") &&
    app228.includes('id="admin-last-text-note"') &&
    app228.includes('btn.getAttribute("aria-disabled") === "true"') &&
    css228.includes("button.is-disabled"));
  // (36) announce serializado em fila
  check("pos-2.28 (36) announce em fila serializada",
    app228.includes("const announceQueue = [];") &&
    app228.includes("function pumpAnnounceQueue()") &&
    !app228.includes("let announceGen"));
  // (37) horarios ao voltar + reduced-motion ao vivo
  check("pos-2.28 (37) visibilidade e reduced-motion ao vivo",
    app228.includes("renderChannels();\n  renderMembers();\n});") &&
    app228.includes("const reducedMotionQuery") &&
    app228.includes('reducedMotionQuery.addEventListener("change", applyA11y)'));
  // (38) autocomplete correto por campo, um current-password no login
  const loginForm = html228.slice(html228.indexOf('id="login-form"'),
    html228.indexOf("</form>", html228.indexOf('id="login-form"')));
  check("pos-2.28 (38) autocomplete login e novo codigo",
    (loginForm.match(/autocomplete="current-password"/g) || []).length === 1 &&
    /id="pin-input"[^>]*autocomplete="off"/.test(html228) &&
    /id="dono-input"[^>]*autocomplete="off"/.test(html228) &&
    /id="set-pin-new"[^>]*autocomplete="new-password"/.test(html228) &&
    /id="set-pin-current"[^>]*autocomplete="current-password"/.test(html228));
  // (39) tile rotulado na criacao e no video
  check("pos-2.28 (39) tile group rotulado",
    app228.includes("grupo já nasce rotulado") &&
    app228.includes('video.setAttribute("aria-label",') &&
    app228.includes("Prévia da transmissão de "));
}


// Pos-2.28.0 servidor + desktop/scripts/infra: itens 1-5,13-35
{
  const norm=(f)=>fs.readFileSync(path.join(dir,f),"utf8").replace(/\r\n/g,"\n");
  const srv=norm("src/main.rs"), wf228=norm(".github/workflows/publicar-app.yml"),
    nuvem228=norm("instalar-na-nuvem.sh"), desk228=norm("desktop/src-tauri/src/main.rs"),
    shellHtml=norm("desktop/src/index.html"), shellJs=norm("desktop/src/main.js"),
    pub228=norm("PUBLICAR-VERSAO.mjs"), linkPs1=norm("PUBLICAR-LINK.ps1"),
    preparar228=norm("PREPARAR-GITHUB.bat"), compilar228=norm("desktop/COMPILAR-APP.bat"),
    iniciar228=norm("INICIAR.bat"), iniciarSh228=norm("iniciar.sh"),
    linkSh228=norm("iniciar-com-link.sh");
  check("pos-2.28 (1) curl globoff nos tres usos",
    (srv.match(/"--globoff"/g)||[]).length >= 3 &&
    srv.includes("fn curl_globoff_nos_tres_usos"));
  check("pos-2.28 (2) orcamento escape JSON e aviso save",
    srv.includes("fn json_string_bytes") &&
    srv.includes('"save_failed_over_cap"') && srv.includes('"save_failed"'));
  check("pos-2.28 (3) republicar antiga nao rebaixa latest",
    wf228.includes("--draft=false --latest=false") &&
    wf228.includes("gh release edit $env:TAG_RELEASE --latest=false"));
  check("pos-2.28 (4/19/33) identidade, probe e localhost ponto",
    shellJs.includes("icon-192") && shellJs.includes("apple-touch") &&
    desk228.includes("url_local_do_app") && desk228.includes("tauri.localhost."));
  check("pos-2.28 (5/27/28/35) instalador carimbo firewall env gpg",
    nuvem228.includes("--force-recreate") &&
    nuvem228.includes("9DC858229FC7DD38854AE2D88D81803C0EBFCD88"));
  check("pos-2.28 (13) casca desktop aria e contraste",
    !shellHtml.includes('aria-pressed') &&
    norm("desktop/src/style.css").includes(":focus-visible") &&
    shellHtml.includes("aria-label=") && norm("desktop/src/style.css").includes("#ff7a7d"));
  check("pos-2.28 (18) PUBLICAR-LINK falha nao mata vigia",
    linkPs1.includes("try") && linkPs1.includes("Publicar-Link"));
  check("pos-2.28 (20-24) desktop download log connect update mencao",
    desk228.includes("data:") && desk228.includes("99+"));
  check("pos-2.28 (25/26) LAN por FST_BIND e kill escalado",
    iniciar228.includes("FST_BIND") && iniciarSh228.includes("FST_BIND") &&
    linkSh228.includes("encerrar_pid"));
  check("pos-2.28 (29/30) CI node20 e coturn sem compose-up",
    wf228.includes("node-version: 20") &&
    !wf228.includes("continue-on-error: true") &&
    !wf228.includes("docker compose up") &&
    wf228.includes("compose config --format json"));
  check("pos-2.28 (31/32) preparar ACL e compilar prova CLI",
    preparar228.includes("restringir-acl-chave") &&
    compilar228.includes("CreateNew"));
  check("pos-2.28 (34) publicador migracao sempre na retomada",
    pub228.includes('gravar(preparar("versao", versao), { backupTauri: true });'));
}


// Pos-2.29.0 (2.30.0): 33 itens — servidor/cliente/desktop/scripts/infra.
// Checks dos itens principais pedidos: 1,2,4,5,7,8,9,12,13,14,
// 15,16,17,18 e 27-33. Onde a funcao e pura/extraivel, roda de
// verdade; onde e Rust/shell/.bat, confere a forma + o teste
// unitario/comportamento que o CI executa na plataforma certa.
{
  const norm = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const srv = norm("src/main.rs"), app229 = norm("web/app.js"),
    css229 = norm("web/style.css"), html229 = norm("web/index.html"),
    sw229 = norm("web/sw.js"), pub229 = norm("PUBLICAR-VERSAO.mjs"),
    desk229 = norm("desktop/src-tauri/src/main.rs"),
    deskJs229 = norm("desktop/src/main.js"),
    cap229 = fs.existsSync(path.join(dir,
      "desktop/src-tauri/capabilities/remote-fst.json"))
      ? norm("desktop/src-tauri/capabilities/remote-fst.json") : "",
    wf229 = norm(".github/workflows/publicar-app.yml"),
    compose229 = norm("docker-compose.yml"), caddy229 = norm("Caddyfile"),
    iniciarSh229 = norm("iniciar.sh"), linkSh229 = norm("iniciar-com-link.sh"),
    nuvem229 = norm("instalar-na-nuvem.sh"),
    iniciarBat229 = norm("INICIAR.bat"), linkBat229 = norm("INICIAR-COM-LINK.bat"),
    prepararBat229 = norm("PREPARAR-GITHUB.bat"),
    publicarBat229 = norm("PUBLICAR-ATUALIZACAO.bat"),
    compilarBat229 = norm("desktop/COMPILAR-APP.bat"),
    vigia229 = norm("PUBLICAR-LINK.ps1"),
    readme229 = norm("README.md"), deskReadme229 = norm("desktop/README.md");

  // (1) auth_key estruturada: comprimento prefixado, pipe e dado.
  // Apelido "xN|yN" rotacionando nao cria balde agregado novo:
  // agregado escopo+IP (20) barra, primario por apelido (5) fica,
  // codigo pessoal sem agregado, colisao da chave velha distinta.
  check("pos-2.29 (1) auth_key estruturada, pipe nao contorna agregado",
    srv.includes('format!("v2:{}:{}:{}:{}:{}:{}",') &&
    srv.includes("scope.len(), scope, ip.len(), ip, name.len(), name") &&
    srv.includes("fn auth_key_field(key: &str, pos: usize)") &&
    srv.includes("let end = start.checked_add(len)?;") &&
    srv.includes('format!("v2agg:{}:{}:{}:{}",') &&
    srv.includes("let mut buckets = vec![(key.to_string(), 5u32)];") &&
    srv.includes('if scope == "servidor" || scope == "dono"') &&
    !srv.includes("rsplit('|')") && !srv.includes("split('|')") &&
    srv.includes("fn balde_senha_pipe_no_apelido_nao_contorna_agregado()") &&
    srv.includes('auth_key("servidor", "203.0.113.7", "x19|y19")') &&
    srv.includes('assert_ne!(auth_key("servidor", "1.2.3.4", "a|b"),') &&
    srv.includes('auth_key("codigo", "203.0.113.7", "a|b")).len(), 2)'));

  // (2) hex_decode total: bytes + nibble, sem fatiar &str por byte.
  check("pos-2.29 (2) hex_decode sem panic em hash adulterado",
    srv.includes("let bytes = text.as_bytes();") &&
    srv.includes("if !bytes.len().is_multiple_of(2)") &&
    srv.includes("bytes.as_chunks::<2>().0.iter()") &&
    srv.includes("b'0'..=b'9'") && srv.includes("b'a'..=b'f'") &&
    srv.includes("b'A'..=b'F'") &&
    !srv.includes("&text[i..i + 2]") &&
    srv.includes("fn hash_legado_adulterado_nao_entra_em_panic()") &&
    srv.includes('assert_eq!(hex_decode("00ff10"), Some(vec![0x00, 0xff, 0x10]));') &&
    srv.includes('"éé", "aé", "é", "zz", "0g", "abc", "🦊🦊"') &&
    srv.includes('format!("v1$1000$éé${}", digest)'));

  // (4) spoilerSafeText: mascara fechado, aberto e multiplo; e
  // TODA superficie de trecho passa por ele (DM, toast/notificacao,
  // mencoes, fixadas, folha, respondendo, citacao, busca, aria).
  const spStart = app229.indexOf("function spoilerSafeText(text)");
  const spEnd = app229.indexOf("// Pós-2.28.0 (8): rótulo", spStart);
  const spoilerSafeText = new Function(
    app229.slice(spStart, spEnd) + "\nreturn spoilerSafeText;")();
  check("pos-2.29 (4) spoilerSafeText mascara em todas as superficies",
    spStart > -1 &&
    spoilerSafeText("oi ||segredo|| tchau") === "oi spoiler oculto tchau" &&
    spoilerSafeText("a ||um|| b ||dois|| c") ===
      "a spoiler oculto b spoiler oculto c" &&
    spoilerSafeText("a ||sem fechar o resto") === "a spoiler oculto" &&
    spoilerSafeText("sem spoiler") === "sem spoiler" &&
    spoilerSafeText(null) === "" && spoilerSafeText(undefined) === "" &&
    (app229.match(/spoilerSafeText\(/g) || []).length >= 14 &&
    app229.includes("spoilerSafeText((summary && summary.last_content)") &&
    app229.includes("cutText(spoilerSafeText(m.content)") &&
    app229.includes("const preview = spoilerSafeText(m.content)") &&
    app229.includes("cutText(spoilerSafeText(m.content ||") &&
    app229.includes("spoilerSafeText(m.reply_to.content)") &&
    app229.includes("spoilerSafeText(item.content)") &&
    app229.includes("const text = spoilerSafeText(m.content).trim()") &&
    app229.includes("spoilerSafeText(msg.content)"));
  check("pos-2.29 (4) busca nao casa nem mostra dentro do spoiler",
    searchMessages(
      [{ id: "1", author: "Bia", content: "oi ||segredo|| tchau" },
       { id: "2", author: "Ze", content: "segredo aberto" }],
      "segredo").map((m) => m.id).join() === "2" &&
    !highlightSnippet("oi ||segredo|| tchau", "tchau")
      .includes("segredo") &&
    highlightSnippet("oi ||segredo|| tchau", "tchau")
      .includes("spoiler oculto") &&
    dmPreviewLabel({ last_content: "oi ||segredo||", last_from: "Bia" },
      "Rafael").includes("spoiler oculto") &&
    !dmPreviewLabel({ last_content: "oi ||segredo||", last_from: "Bia" },
      "Rafael").includes("segredo"));

  // (5) cabecalho celular: degraus de largura vencem o
  // min-width:44px do pointer:coarse; altura de toque fica 44px.
  // Conta do pior caso: 8 botoes + titulo minimo + bolinha
  // (9px+2) + 9 gaps de 2px + padding 12px cabe em 390/360/320.
  const css229Tail = css229.slice(css229.indexOf("Pós-2.29.0 — cliente"));
  const degraus = [...css229Tail.matchAll(
    /@media \(max-width: (\d+)px\) \{\s+#chat-header \.head-btn \{ width: (\d+)px/g)]
    .map((m) => [Number(m[1]), Number(m[2])]);
  const cabe = (vw, w, tituloMin) =>
    8 * w + tituloMin + 11 + 9 * 2 + 12 <= vw;
  check("pos-2.29 (5) cabecalho celular degraus cabem 320/360/390",
    css229Tail.includes("width: 38px; height: 44px;") &&
    css229Tail.includes("min-width: 0; min-height: 44px; flex: none;") &&
    JSON.stringify(degraus) ===
      JSON.stringify([[400, 36], [380, 34], [340, 30]]) &&
    cabe(390, 36, 32) && cabe(360, 34, 32) && cabe(320, 30, 24) &&
    css229Tail.includes("#channel-title { flex: 1 1 32px; min-width: 32px; }") &&
    css229Tail.includes("#channel-title { min-width: 24px; }") &&
    css229Tail.includes("body.mobile-search-open #btn-search-back,") &&
    css229Tail.includes("body.search-open #btn-search-back { min-width: 0; }"));

  // (7) selects "salvar depois" sujos sobrevivem ao snapshot;
  // select imediato continua so com foco (servidor manda no valor);
  // canal apagado no meio vira opcao visivel, nao some em silencio.
  check("pos-2.29 (7) selects admin salvar-depois preservam edicao suja",
    app229.includes("const ADMIN_SAVE_LATER_SELECTS = new Set([") &&
    app229.includes('"admin-welcome-channel", "admin-afk-channel", "admin-automod-action"') &&
    ["admin-welcome-channel", "admin-afk-channel", "admin-automod-action"]
      .every((id) => html229.includes(`id="${id}"`)) &&
    app229.includes("const saveLater = ADMIN_SAVE_LATER_SELECTS.has(el.id)") && app229.includes("data-admin-move-target") &&
    app229.includes("out.set(key, { focused: true, focusOnly: true })") &&
    app229.includes("if (!focused && !el.dataset.adminDirty) continue;") &&
    app229.includes('opt.textContent = "(canal removido)";') &&
    app229.includes("el.appendChild(opt);") &&
    adminRestoreDecision({ value: "canal-novo", checked: false },
      { value: "canal-velho", checked: false }).restore === true &&
    adminRestoreDecision({ value: "canal-novo", checked: false },
      { value: "canal-novo", checked: false }).restore === false);

  // (8) keyboardInset com escala: pinch zoom nao encolhe o app,
  // teclado de verdade (mesmo com zoom) continua contando.
  check("pos-2.29 (8) keyboardInset escala separa pinch de teclado",
    keyboardInsetPx(800, 400, 0, 2) === 0 &&
    keyboardInsetPx(800, 500, 0, 1.5) === 0 &&
    keyboardInsetPx(800, 300, 0, 2) === 200 &&
    keyboardInsetPx(800, 400, 20, 1.5) === 180 &&
    keyboardInsetPx(800, 500, 0, 1) === 300 &&
    keyboardInsetPx(800, 500, 0, 0.5) === 300 &&
    keyboardInsetPx(800, 500, 0, NaN) === 300 &&
    keyboardInsetPx(800, 500, 0) === 300 &&
    keyboardInsetPx(800, 760, 0, 1) === 0 &&
    app229.includes("vv.height, vv.offsetTop, vv.scale)"));

  // (9) contraste do enviar: accent clareado 35% p/ branco sobre
  // o --bg-3 FINAL de Escuro/Cinza >= 4,5:1 (accent puro < 3:1);
  // Onix (padrao) fora da regra.
  const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const lum = (rgb) => rgb.map((v) => {
      const c = v / 255;
      return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    }).reduce((s, c, i) => s + c * [0.2126, 0.7152, 0.0722][i], 0);
  const contraste = (a, b) => {
    const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
    return (hi + 0.05) / (lo + 0.05);
  };
  const accent = hexRgb("#5865f2");
  const accentTexto = accent.map((v) => Math.round(v * 0.35 + 255 * 0.65));
  const bgEscuro = hexRgb("#383a40"), bgCinza = hexRgb("#51535b");
  check("pos-2.29 (9) contraste enviar escuro/cinza >=4.5, onix intacto",
    css229Tail.includes('[data-theme="escuro"], [data-theme="cinza"] {') &&
    css229Tail.includes(
      "--accent-text: color-mix(in srgb, var(--accent) 35%, #fff);") &&
    !css229Tail.includes('[data-theme="onix"]') &&
    css229.includes("#send-btn { color: var(--accent-text); }") &&
    contraste(accent, bgEscuro) < 3 && contraste(accent, bgCinza) < 3 &&
    contraste(accentTexto, bgEscuro) >= 4.5 &&
    contraste(accentTexto, bgCinza) >= 4.5);

  // (12) link .sh: grava/confere o local ANTES de publicar o novo
  // (host liberado pelo servidor e o do arquivo local); falha
  // local = nao publica e devolve falha p/ quem chama tentar.
  const gateLocal = linkSh229.indexOf(
    'if [ -n "$novo_link" ] && ! gravar_local; then');
  check("pos-2.29 (12) link sh grava local antes de publicar host",
    linkSh229.includes("gravar_local() {") &&
    linkSh229.includes("publicacao marcada como falhada") &&
    linkSh229.includes('conferido="$(tr -d \'[:space:]\' < link-atual.txt 2>/dev/null)"') &&
    linkSh229.includes('if [ "$conferido" != "$novo_link" ]; then') &&
    gateLocal > -1 &&
    gateLocal < linkSh229.indexOf('push -q origin "$commit:main"') &&
    linkSh229.includes(
      "Link NAO publicado: sem gravar o link-atual.txt local") &&
    linkSh229.includes('if [ "$atual" = "$novo_link" ]; then gravar_local; return $?; fi') &&
    linkSh229.includes("limpeza marcada como falhada"));

  // (13) validar-updater: conf real passa; cada inseguranca
  // (tag manual sem migracao) e recusada com erro nomeado.
  const segIni = pub229.indexOf("const CSP_ESPERADA =");
  const segFim = pub229.indexOf("function validarUpdaterConf", segIni);
  const { validarSegurancaTauri } = new Function(
    "fs", "path", "crypto",
    pub229.slice(segIni, segFim) +
    "\nreturn { validarSegurancaTauri, CSP_ESPERADA };")(
    fs, path, { createHash });
  const confReal = JSON.parse(norm("desktop/src-tauri/tauri.conf.json"));
  // 2.40.0 itens 3/4: conf migrado carrega o hook NSIS.
  confReal.bundle.windows.nsis = {
    ...(confReal.bundle.windows.nsis || {}),
    installerHooks: "installer-hooks.nsh",
  };
  const recusa = (mexe) => {
    const copia = JSON.parse(JSON.stringify(confReal));
    mexe(copia);
    try { validarSegurancaTauri(copia); return false; }
    catch { return true; }
  };
  let confRealOk = true;
  try { validarSegurancaTauri(confReal); } catch { confRealOk = false; }
  check("pos-2.29 (13) validar-updater recusa tauri.conf inseguro",
    segIni > -1 && confRealOk &&
    recusa((j) => { j.app.withGlobalTauri = true; }) &&
    recusa((j) => { j.app.windows = [{ label: "main" }]; }) &&
    recusa((j) => { j.app.security.csp = null; }) &&
    recusa((j) => { j.app.security.csp = "default-src *"; }) &&
    recusa((j) => {
      j.app.security.dangerousDisableAssetCspModification = true; }) &&
    recusa((j) => {
      j.app.security.assetProtocol = { enable: true, scope: ["**"] }; }) &&
    recusa((j) => { j.app.security.capabilities = ["default"]; }) &&
    recusa((j) => { j.bundle.createUpdaterArtifacts = false; }) &&
    // pos-2.36.0 itens 1/25: bundle sem downgrade manual,
    // updater rebaixando e WebView2 sem piso sao recusados.
    recusa((j) => { j.bundle.windows.allowDowngrades = false; }) &&
    recusa((j) => { j.plugins.updater.allowDowngrades = true; }) &&
    recusa((j) => { delete j.plugins.updater.allowDowngrades; }) &&
    recusa((j) => { delete j.bundle.windows.minimumWebview2Version; }) &&
    recusa((j) => {
      j.bundle.windows.minimumWebview2Version = "90.0.0.0"; }) &&
    recusa((j) => { delete j.bundle.windows.nsis.installerHooks; }) &&
    recusa((j) => {
      j.bundle.windows.nsis.installerHooks = "outro.nsh"; }) &&
    pub229.includes("validarSegurancaTauri(j);") &&
    (wf229.match(/validar-updater/g) || []).length >= 4);

  // (14) URL mascarada: credencial nunca ecoa em tela/log/erro,
  // nos tres lugares (publicador, link .sh, vigia .ps1).
  const pubIni = pub229.indexOf("const SENHAS_DE_EXEMPLO");
  const pubFim = pub229.indexOf("function ler(rel)", pubIni);
  const pubApi = new Function(pub229.slice(pubIni, pubFim) +
    "\nreturn { conteudoSuspeito, mascararUrl };")();
  const urlComSenha = "https://usuario:" + "segredo123" +
    "@github.com/dono/repo.git";
  check("pos-2.29 (14) URL mascarada sem credencial em tela/log",
    pubApi.mascararUrl(urlComSenha) ===
      "https://***@github.com/dono/repo.git" &&
    !pubApi.mascararUrl(urlComSenha).includes("segredo123") &&
    pubApi.mascararUrl("https://x.test/a?token=abc123&b=1") ===
      "https://x.test/a?token=***&b=1" &&
    pubApi.mascararUrl("https://x.test/a?b=1&password=abc123") ===
      "https://x.test/a?b=1&password=***" &&
    pubApi.mascararUrl("https://github.com/dono/repo.git") ===
      "https://github.com/dono/repo.git" &&
    pubApi.mascararUrl("git@github.com:dono/repo.git") ===
      "git@github.com:dono/repo.git" &&
    linkSh229.includes("mascarar_url() {") &&
    linkSh229.includes('$(mascarar_url "$push_url")') &&
    vigia229.includes("function Mascarar-Url([string]$Texto)") &&
    vigia229.includes("$(Mascarar-Url $pushUrl)") &&
    pub229.includes("mascararUrl(pushUrl)") &&
    pub229.includes("mascararUrl(urlRepo)"));

  // (15) variavel herdada vazia nos .sh: apagada com aviso antes
  // de porta/senha/bind; no .bat, vazia ja e "nao definida".
  check("pos-2.29 (15) variavel vazia herdada nao derruba lancador sh",
    iniciarSh229.includes(
      "for _fst_var in FST_SENHA FST_BIND FST_LAN FST_PORT FST_DONO_SENHA; do") &&
    linkSh229.includes("for _fst_var in FST_SENHA FST_DONO_SENHA FST_PORT; do") &&
    [iniciarSh229, linkSh229].every((t) =>
      t.includes('[ -n "${!_fst_var+x}" ]') &&
      (t.includes('[ -z "${!_fst_var}" ]') ||
        t.includes('[ -z "${!_fst_var//[[:space:]]/}" ]')) &&
      t.includes("estava definida mas VAZIA") &&
      t.includes('unset "$_fst_var"')) &&
    iniciarSh229.indexOf("VAZIA no ambiente") <
      iniciarSh229.indexOf('PORTA="${FST_PORT:-3000}"') &&
    linkSh229.indexOf("VAZIA no ambiente") <
      linkSh229.indexOf('PORTA="${FST_PORT:-3000}"'));

  // (16) CARGO_TARGET_DIR herdado neutralizado em todo lancador
  // (build e execucao na mesma pasta, sem binario velho).
  check("pos-2.29 (16) CARGO_TARGET_DIR herdado neutralizado",
    [iniciarSh229, linkSh229].every((t) =>
      t.includes('if [ -n "${CARGO_TARGET_DIR:-}" ]; then') &&
      t.includes("unset CARGO_TARGET_DIR")) &&
    [iniciarBat229, linkBat229, compilarBat229].every((t) =>
      t.includes("if defined CARGO_TARGET_DIR echo [AVISO]") &&
      t.includes('set "CARGO_TARGET_DIR="')));

  // (17) trim de FST_BIND/FST_LAN igual ao servidor (anuncio nao
  // diz LAN aberta p/ loopback com espacos, nem esconde 0.0.0.0).
  check("pos-2.29 (17) espacos FST_BIND/FST_LAN aparados igual servidor",
    iniciarSh229.includes("aparar() {") &&
    iniciarSh229.includes('FST_BIND="$(aparar "$FST_BIND")"') &&
    iniciarSh229.includes('FST_LAN="$(aparar "$FST_LAN")"') &&
    iniciarSh229.includes("FST_BIND so tinha espacos; ignorando") &&
    iniciarBat229.includes("call :apara FST_BIND") &&
    iniciarBat229.includes("call :apara FST_LAN") &&
    iniciarBat229.includes("FST_LAN so tinha espacos") &&
    iniciarSh229.includes("FST_LAN so tinha espacos") &&
    iniciarBat229.includes(":apara_ini") &&
    iniciarBat229.includes(":apara_fim") &&
    srv.includes("bind.and_then(|b| b.trim().parse::<IpAddr>().ok())") &&
    srv.includes("lan.map(|v| v.trim().to_lowercase())") &&
    linkBat229.includes('set "FST_BIND=127.0.0.1"') &&
    linkSh229.includes('export FST_BIND="127.0.0.1"'));

  // (18) vigia de subida: sobe antes de senha/build/tunel, limpa
  // orfao+link se a janela fechar no meio; principal assume depois.
  check("pos-2.29 (18) vigia de subida nao deixa orfao nem link",
    linkBat229.includes('set "LV_SUBIDA_ARG=-Subida"') &&
    linkBat229.indexOf("VIGIA_SUBIDA_PID") <
      linkBat229.indexOf("Senha do servidor: exigida") &&
    linkBat229.includes("Vigia de subida cumprido: encerra") &&
    vigia229.includes("[switch]$Subida") &&
    vigia229.includes("if ($Subida -and -not $paiVivo) {") &&
    vigia229.includes("Encerrar-Orfao 0 'ferramentas\\cloudflared.exe' ''") &&
    vigia229.includes("Encerrar-Orfao 0 'target\\release\\fst.exe' ''") &&
    vigia229.includes("$limiar = if ($Subida) { 90 } else { 180 }") &&
    vigia229.includes("Limpar-Link-ComRetry"));

  // (27) desktop: download da config recusado, data: com origem,
  // extensoes novas, shim so no frame principal.
  check("pos-2.29 (27) desktop download/data/extensoes/shim",
    desk229.includes("download recusado nas configuracoes") &&
    desk229.includes("let origem_ok = pagina_atual") &&
    desk229.includes("mesma_origem(atual, &salvo_url)") &&
    desk229.includes('"xll" | "xla" | "wll" | "accde" | "accdr"') &&
    desk229.includes('"vsix" | "ipa" | "xapk" | "apks" | "mobileconfig"') &&
    desk229.includes('"ahk" | "au3" | "ps2" | "psc2"') &&
    desk229.includes("if (window.top === window.self) {") &&
    (cap229 === "" ||
      cap229.includes('"identifier": "remote-fst"')) &&
    desk229.includes("registrar_capability_servidor"));
  // (27) desktop: DPI fisico, Mouse2 em voz, bandeja pos-Explorer,
  // panic com log, lock envenenado recupera, config viva sem leitura.
  check("pos-2.29 (27) desktop DPI/mouse2/bandeja/panic/locks/config",
    desk229.includes("window_phys_x: Option<i32>") &&
    desk229.includes("tauri::PhysicalSize::new(") &&
    desk229.includes("fn geometria_ajustada") &&
    desk229.includes("tauri::PhysicalPosition::new(") &&
    desk229.includes("static MOUSE2_SUPRIMIDO") &&
    desk229.includes("EM_VOZ_ATOMICO.load(Ordering::Relaxed)") &&
    desk229.includes("JANELA_MAIN_HWND.load(Ordering::Relaxed)") &&
    desk229.includes('let nome_msg: Vec<u16> = "TaskbarCreated\\0"') &&
    desk229.includes("fn vigiar_bandeja_explorer(app: AppHandle)") &&
    desk229.includes("fn instalar_hook_panic()") &&
    desk229.includes('dir.join("fst-desktop.log")') &&
    (desk229.match(/unwrap_or_else\(\|e\| e\.into_inner\(\)\)/g) || [])
      .length >= 5 &&
    deskJs229.includes("Listeners mesmo sem config (pos-2.29.0 item 27)") &&
    deskJs229.includes("preencherForm(config, { soNaoMexidos: botoesLigados })"));

  // (28) publicador: padroes novos de segredo barram de verdade
  // (Bearer, URL com senha, base64 quebrado) sem falso positivo.
  const bearer = "Authori" + "zation: Bear" + "er " +
    "abc123def456ghi789jkl012mno345";
  const blobQuebrado = Buffer.from(
    "untrusted comment: minisign " + "sec" + "ret key\n" +
    "RWRTYQ".repeat(30), "utf8").toString("base64");
  const blobLinhas = blobQuebrado.match(/.{1,40}/g).join("\n");
  // usuario/segredo sao placeholder conhecido (ignorado de
  // proposito); credencial com cara real barra.
  const urlSenhaReal = "https://rafael:" + "X9k2mQ7z" +
    "@github.com/dono/repo.git";
  check("pos-2.29 (28) publicador barra bearer/url-senha/base64 quebrado",
    pubApi.conteudoSuspeito("x.txt", Buffer.from(bearer)) !== null &&
    pubApi.conteudoSuspeito("x.txt", Buffer.from(urlSenhaReal)) !== null &&
    pubApi.conteudoSuspeito("x.txt", Buffer.from(urlComSenha)) === null &&
    pubApi.conteudoSuspeito("x.txt", Buffer.from(blobLinhas)) !== null &&
    pubApi.conteudoSuspeito("x.txt",
      Buffer.from("Bear" + "er <redacted>")) === null &&
    pubApi.conteudoSuspeito("x.txt",
      Buffer.from("https://usuario:senha@exemplo.test/repo")) === null &&
    pubApi.conteudoSuspeito("testes-logica.mjs",
      Buffer.from(norm("testes-logica.mjs"))) === null);
  // (28) publicador: restauracao atomica, ambiente Git herdado
  // fora, obrigatorios na arvore, porcelain -z, autor/tagger.
  const obrigatorios = [...pub229.matchAll(
    /const ARQUIVOS_OBRIGATORIOS = \[([\s\S]*?)\];/g)]
    .flatMap((m) => [...m[1].matchAll(/"([^"]+)"/g)].map((x) => x[1]));
  check("pos-2.29 (28) publicador atomico/git-env/obrigatorios/porcelain",
    pub229.includes("Restauracao ATOMICA (pos-2.29.0 item 28)") &&
    pub229.includes("else gravarAtomico(p, originais.get(rel));") &&
    pub229.includes("falhasRestauracao.push") &&
    pub229.includes("const GIT_ENV_FORA = [") &&
    pub229.includes('"GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"') &&
    pub229.includes("/^GIT_CONFIG_(KEY|VALUE)_\\d+$/") &&
    pub229.includes("env: ambienteGit()") &&
    obrigatorios.length >= 25 &&
    obrigatorios.every((rel) => fs.existsSync(path.join(dir, rel))) &&
    pub229.includes('git(["status", "--porcelain", "-z"])') &&
    pub229.includes('"--format=%H%x1f%an <%ae> %cn <%ce>%n%B%x1e"') &&
    pub229.includes('"--format=%(refname:short)%x1f%(taggername) <%(taggeremail)>%n%(contents)%x1e"') &&
    linkSh229.includes("unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE"));

  // (29) scripts Windows: PowerShell ausente e erro honesto nos
  // cinco .bat; vigia conferido, GUID, teto de log, PID certo,
  // gracioso, heartbeat com PID, exe movido, PREPARAR symlink/clip.
  check("pos-2.29 (29) scripts windows powershell/vigia/log/pid/preparar",
    [iniciarBat229, linkBat229, prepararBat229, publicarBat229,
     compilarBat229].every((t) =>
      t.includes("where powershell >nul 2>nul") &&
      t.includes("O PowerShell nao foi encontrado")) &&
    linkBat229.includes("Vigia principal CONFERIDO (item 29)") &&
    linkBat229.includes("call :pid_vivo !VIGIA_PID!") &&
    linkBat229.includes('set "LOG_SUFIXO=!RANDOM!-!RANDOM!-!RANDOM!-!RANDOM!"') &&
    linkBat229.includes("Teto de log na sessao (item 29)") &&
    linkBat229.includes("$_.Length -gt 20MB") &&
    linkBat229.includes("Itera TODOS os listeners (item 29)") &&
    linkBat229.includes("echo vivo !PAI_PID! !LOG_SUFIXO!>") &&
    vigia229.includes("[int]$Matches[1] -ne $PaiPid") &&
    vigia229.includes("function CaminhoExe([string]$ExeRelativo)") &&
    vigia229.includes("return [IO.Path]::GetFullPath((Join-Path $PSScriptRoot $ExeRelativo))") &&
    vigia229.includes("function Encerrar-Gracioso([int]$ProcessoPid)") &&
    !vigia229.includes(".CloseMainWindow()") &&
    prepararBat229.includes("Symlink/junction recusado (pos-2.29.0 item 29)") &&
    prepararBat229.includes("[IO.FileAttributes]::ReparsePoint") &&
    prepararBat229.includes("Confere o que ficou na area (item 29)") &&
    prepararBat229.includes("[System.Windows.Forms.Clipboard]::GetText().Trim() -eq $chave"));

  // (30) scripts .sh: health exato, porta antes do build, senha
  // em caracteres, symlink resolvido, dominio sem apagar espaco
  // do meio, .env igual ao Compose, hash symlink/modo, rules sem
  // seguir link, prova so-local nao grava sucesso.
  check("pos-2.29 (30) scripts sh health/porta/locale/symlink/env/hash",
    [iniciarSh229, linkSh229, nuvem229].every((t) =>
      t.includes('while [ -L "$_fst_script" ]') &&
      t.includes('cd "$(dirname "$_fst_script")" || exit 1') &&
      t.includes("comprimento_texto() {") &&
      t.includes("LC_ALL=C.UTF-8 wc -m")) &&
    [iniciarSh229, linkSh229, nuvem229].every((t) =>
      t.includes("= '{\"status\":\"ok\"}' ]")) &&
    iniciarSh229.indexOf("Porta ocupada conferida ANTES de compilar") <
      iniciarSh229.indexOf("cargo build --release --locked") &&
    nuvem229.includes("aparar_bordas() {") &&
    nuvem229.includes("Espaco no meio agora e erro de validacao") &&
    nuvem229.includes("Paridade com o parser do Compose (pos-2.29.0 item 30)") &&
    nuvem229.includes('valor="${valor%%[[:space:]]#*}"') &&
    nuvem229.includes('valor="${valor//\\$\\$/$}"') &&
    nuvem229.includes("\\( -type f -o -type l \\) -printf '%m %y %p -> %l\\n'") &&
    nuvem229.includes("if sudo test -L /etc/iptables || sudo test -L \"$arquivo\"; then") &&
    nuvem229.includes("sucesso_provado=1") &&
    nuvem229.includes('[ "$stun_ok" = "1" ] || sucesso_provado=0') &&
    nuvem229.includes('[ "$https_ok" = "1" ] || sucesso_provado=0') &&
    nuvem229.includes('if [ "$sucesso_provado" = "1" ]; then'));

  // (31) compose/Caddy: init nos tres servicos, faixas v6 de
  // transicao negadas (compose + conferencia do CI), idle 5m
  // reconciliado com o ping, health de corpo exato.
  check("pos-2.29 (31) compose/caddy init/faixas-v6/idle/health",
    (compose229.match(/^\s+init: true$/gm) || []).length === 3 &&
    compose229.includes(
      '"--denied-peer-ip=2001:0::-2001:0:ffff:ffff:ffff:ffff:ffff:ffff"') &&
    compose229.includes(
      '"--denied-peer-ip=2001:2:0::-2001:2:0:ffff:ffff:ffff:ffff:ffff"') &&
    compose229.includes(
      '"--denied-peer-ip=2001:20::-2001:2f:ffff:ffff:ffff:ffff:ffff:ffff"') &&
    compose229.includes(
      '"--denied-peer-ip=2002::-2002:ffff:ffff:ffff:ffff:ffff:ffff:ffff"') &&
    compose229.includes(
      '"--denied-peer-ip=2001:10::-2001:1f:ffff:ffff:ffff:ffff:ffff:ffff"') &&
    wf229.includes('"2001::/32", "2001:2::/48", "2001:10::/28",') &&
    wf229.includes('"2001:20::/28", "2002::/16"]') &&
    caddy229.includes("\t\t\tidle 5m") &&
    caddy229.includes("ping WS de 30s mantem viva") &&
    compose229.includes("tr -d '[:space:]'") &&
    compose229.includes('\\"status\\":\\"ok\\"'));

  // (32) CI: sem paths-ignore p/ tag, main testa se a tag falhar,
  // bundle com contrato web/servidor, dispatch cedo, pinos.
  check("pos-2.29 (32) CI tag/main/bundle/dispatch/pinos sem compose-up",
    !wf229.includes("\n    paths-ignore:") &&
    wf229.includes("SEM paths-ignore (pos-2.29.0 item 32)") &&
    wf229.includes("failure|cancelled|timed_out|startup_failure)") &&
    wf229.includes("a main testa em vez de pular") &&
    wf229.includes("nunca pula no escuro") &&
    wf229.includes(
      // 2.38.0 item 25: .bat dispara, desktop/*.md filtrado
      "'^(desktop/|web/|src/main\\.rs|\\.github/workflows/publicar-app\\.yml|.*\\.ps1|.*\\.bat|PUBLICAR-VERSAO\\.mjs|rust-toolchain\\.toml)'") &&
    wf229.includes("'^desktop/.*\\.md$'") &&
    wf229.includes("Tag do dispatch invalida") &&
    wf229.indexOf("Tag do dispatch invalida") <
      wf229.indexOf("arquivos=\"\"") &&
    wf229.includes("node-version: 20.19.0") &&
    wf229.includes("SHELLCHECK_SHA256:") &&
    !wf229.includes("docker compose up"));

  // (33) README: secao pos-2.29 descreve o que foi feito (sem
  // prometer compose-up no CI) e o desktop documenta seguranca.
  const readme229Secao = readme229.slice(
    readme229.indexOf("Auditoria pós-2.29.0"));
  check("pos-2.29 (33) README pos-2.29 coerente com o codigo",
    readme229Secao.includes("desktop/scripts/infra (2.30.0)") &&
    readme229Secao.includes("Link `.sh` não publica sem gravar o") &&
    readme229Secao.includes("guarda do") &&
    readme229Secao.includes("URL") &&
    readme229Secao.includes("vigia de subida no") &&
    readme229Secao.includes("shim `__TAURI__` só no frame") &&
    readme229Secao.includes("`porcelain -z`") &&
    readme229Secao.includes("`paths-ignore`") &&
    readme229Secao.includes("Sem") &&
    readme229Secao.includes("`compose up` no CI, como antes.") &&
    deskReadme229.includes("## Segurança e diagnóstico (pós-2.29.0)") &&
    deskReadme229.includes("frame principal") &&
    deskReadme229.includes("configurações recusa qualquer download") &&
    deskReadme229.includes("fst-desktop.log") &&
    sw229.includes("navigationPreload.enable()"));
}


// Correcao 2.30.1 (tag 2.30.0 falhou + LIGAR-FST fechando):
// 1) lint shell SC1087 em iniciar.sh ($PORTA[..] sem chaves);
// 2) desktop: WNDCLASSW/RegisterClassW exigem a feature
//    Win32_Graphics_Gdi do windows-sys;
// 3) INICIAR-COM-LINK: corpo de :sobe_vigia caiu dentro do
//    bloco de erro sem o rotulo e com :publica_link duplicado
//    - call p/ rotulo inexistente encerra o .bat na hora e a
//    janela fechava sem mensagem. Todo .bat: rotulos unicos e
//    todo call/goto com destino existente.
{
  const norm301 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const bats301 = ["INICIAR.bat", "INICIAR-COM-LINK.bat",
    "PREPARAR-GITHUB.bat", "PUBLICAR-ATUALIZACAO.bat",
    "desktop/COMPILAR-APP.bat"];
  const rotulosOk301 = bats301.every((f) => {
    const texto = norm301(f);
    const rotulos = [...texto.matchAll(/^:([A-Za-z0-9_]+)\s*$/gm)]
      .map((m) => m[1].toLowerCase());
    const destinos = [
      ...texto.matchAll(/\bcall\s+:([A-Za-z0-9_]+)/gi),
      ...texto.matchAll(/\bgoto\s+:?([A-Za-z0-9_]+)/gi),
    ].map((m) => m[1].toLowerCase());
    return new Set(rotulos).size === rotulos.length &&
      destinos.every((d) => d === "eof" || rotulos.includes(d));
  });
  const link301 = norm301("INICIAR-COM-LINK.bat");
  check("correcao-2.30.1 rotulos bat unicos, call/goto com destino",
    rotulosOk301 &&
    (link301.match(/^:sobe_vigia\s*$/gm) || []).length === 1 &&
    (link301.match(/^:publica_link\s*$/gm) || []).length === 1 &&
    link301.indexOf("\n:sobe_vigia\n") >
      link301.indexOf(":servidor_caiu") &&
    link301.includes("if defined LINK_ANTERIOR call :publica_link\n  call :libera_trava_ligacao\n  pause"));
  check("correcao-2.30.1 shellcheck SC1087 e feature Gdi do desktop",
    norm301("iniciar.sh").includes("[:.]${PORTA}[[:space:]]") &&
    !norm301("iniciar.sh").includes("[:.]$PORTA[") &&
    norm301("desktop/src-tauri/Cargo.toml")
      .includes('"Win32_Graphics_Gdi"'));
}

// Correcao 2.30.2 (tag 2.30.1 falhou no cargo test do desktop):
// os campos window_phys_* (DPI misto, 2.30.0) entraram na
// struct Config e no Default, mas o config_base() dos testes
// montava Config campo a campo sem eles - E0063, o binario de
// teste nao compilava no Windows. Trava generica: todo campo
// declarado na struct tem que aparecer no config_base().
{
  const main302 = fs.readFileSync(
    path.join(dir, "desktop/src-tauri/src/main.rs"), "utf8")
    .replace(/\r\n/g, "\n");
  const struct302 = main302.match(/struct Config \{([\s\S]*?)\n\}/);
  const base302 = main302.match(
    /fn config_base\(\) -> Config \{\s*Config \{([\s\S]*?)\n        \}/);
  const campos302 = struct302
    ? [...struct302[1].matchAll(/^\s{4}(\w+):/gm)].map((m) => m[1])
    : [];
  check("correcao-2.30.2 config_base cobre todos os campos de Config",
    campos302.length >= 20 && !!base302 &&
    campos302.every((c) =>
      new RegExp(`^\\s+${c}:`, "m").test(base302[1])));
}


// Auditoria pos-2.30.1: 23 itens (2.31.0)
{
  const norm230 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app230 = norm230("web/app.js"), css230 = norm230("web/style.css"),
    sw230 = norm230("web/sw.js"), srv230 = norm230("src/main.rs"),
    wf230 = norm230(".github/workflows/publicar-app.yml"),
    compose230 = norm230("docker-compose.yml"),
    cloud230 = norm230("instalar-na-nuvem.sh"),
    linkBat230 = norm230("INICIAR-COM-LINK.bat"),
    linkSh230 = norm230("iniciar-com-link.sh"),
    preparar230 = norm230("PREPARAR-GITHUB.bat"),
    pub230 = norm230("PUBLICAR-VERSAO.mjs"),
    desk230 = norm230("desktop/src-tauri/src/main.rs");
  check("pos-2.30 (1) Esc resolve confirmacao em qualquer foco",
    app230.includes("activeConfirmCancel") &&
    app230.includes('modal.id === "confirm-modal" && activeConfirmCancel') &&
    app230.includes("if (activeConfirmCancel) activeConfirmCancel();"));
  check("pos-2.30 (2/3/14/15) servidor credencial/zip/moderador/push",
    srv230.includes("Item 2 (pós-2.30.1)") &&
    srv230.includes("validar ZIP agora INFLA de verdade") &&
    srv230.includes("Item 14 (pós-2.30.1)") &&
    srv230.includes("Item 15 (pós-2.30.1)") &&
    srv230.includes("auditoria pos-2.30.1 (servidor): itens 2, 3, 14, 15"));
  check("pos-2.30 (4/9) yt cabecalho estreito e selo castigo legivel",
    css230.includes("Auditoria pós-2.30.1") &&
    css230.includes("#yt-head .vc-btn") &&
    css230.includes("--yellow-text"));
  check("pos-2.30 (5) tema recalcula cor de cargo no lugar",
    app230.includes("function refreshRoleColors()") &&
    app230.includes("refreshRoleColors(); // (5)") &&
    (app230.match(/data-role-color-src/g) || []).length >= 6);
  check("pos-2.30 (6/7) teredo /32 e IP nuvem reconferido",
    compose230.includes(
      '"--denied-peer-ip=2001:0::-2001:0:ffff:ffff:ffff:ffff:ffff:ffff"') &&
    wf230.includes("Publico NAO negado (pos-2.30.1 item 6)") &&
    cloud230.includes("IP reconferido a cada rodada (pos-2.30.1 item 7)"));
  check("pos-2.30 (8) voltar p/ aba reconecta ja",
    reconnectNowPlan({ readyState: 3, online: true }) === true &&
    reconnectNowPlan({ readyState: 1, online: true }) === false &&
    reconnectNowPlan({ readyState: 0, online: true }) === false &&
    reconnectNowPlan({ readyState: 3, online: false }) === false &&
    reconnectNowPlan({ readyState: 3, entryBlocked: true }) === false &&
    app230.includes('window.addEventListener("focus", () => reconnectNow())') &&
    app230.includes('window.addEventListener("pageshow", () => reconnectNow())'));
  check("pos-2.30 (10/11) previa sem listener preso, SW teto unico",
    app230.includes('video.removeEventListener("loadeddata", done)') &&
    sw230.includes("const deadline = Date.now() + 12000") &&
    sw230.includes("fetchComPrazo(req, remaining)"));
  check("pos-2.30 (12) download anexo idle/progresso/externo direto",
    attachmentDownloadPlan("https://x.test/a.png", "https://x.test") === "blob" &&
    attachmentDownloadPlan("https://outro.test/a.png", "https://x.test") === "direct" &&
    attachmentDownloadPlan("javascript:alert(1)", "https://x.test") === "invalid" &&
    downloadProgressText("a.png", 50, 100).includes("50%") &&
    app230.includes("prazo por INATIVIDADE (60s"));
  check("pos-2.30 (13) espaco com modal nao pausa p/ todos",
    ytSpaceShouldToggle({ code: "Space", hasCurrent: true,
      watching: true, modalOpen: true }) === false &&
    ytSpaceShouldToggle({ code: "Space", hasCurrent: true,
      watching: true, layerOpen: true }) === false &&
    app230.includes("layerOpen: !!topOpenLayer()"));
  check("pos-2.30 (16/17/18) log/LAN espacos/link morto",
    linkBat230.includes("Sem zerar LOG_N aqui (pos-2.30.1 item 16)") &&
    norm230("iniciar.sh").includes("FST_LAN so tinha espacos") &&
    norm230("INICIAR.bat").includes("FST_LAN so tinha espacos") &&
    linkBat230.includes("Link morto sem PID do tunel (pos-2.30.1 item 18)") &&
    linkSh230.includes("Link morto com o processo vivo (pos-2.30.1 item 18"));
  check("pos-2.30 (19/20) CI bundle unico/dependabot/pin shellcheck",
    wf230.includes("So-link/so-docs/so-dependabot pula a suite (pos-2.30.1") &&
    wf230.includes("SHELLCHECK_SHA256:") &&
    wf230.includes("Pin manual (pos-2.30.1 item 20") &&
    !wf230.includes("docker compose up"));
  check("pos-2.30 (21) guarda conhece token tunel cloudflare",
    pub230.includes("Token de tunel da Cloudflare (pos-2.30.1 item 21)") &&
    pub230.includes("eyJhIjoi"));
  check("pos-2.30 (22) updater aborta download acima do teto",
    desk230.includes("fn updater_teto_estourado") &&
    desk230.includes("tarefa_download.abort()") &&
    desk230.includes("total anunciado"));
  check("pos-2.30 ligar diagnostico wrapper/passos/log/pipe pai",
    linkBat230.includes("FST_LIGAR_WRAPPER") &&
    linkBat230.includes("[passo 1/6]") &&
    linkBat230.includes("ligar-diagnostico.log") &&
    linkBat230.includes('delims=;') &&
    !linkBat230.includes("$avo|$ticks") &&
    norm230("PUBLICAR-LINK.ps1").includes("Heartbeat fresco prova a janela viva"));
  check("pos-2.30 (23) preparar nao cai na sub-rotina, carimbo aplicado",
    preparar230.includes("Fim do fluxo principal (pos-2.30.1 item 23)") &&
    cloud230.includes("Carimbo = config APLICADA (pos-2.30.1 item 23)"));
}

// Correcao 2.31.1: vigia do link nao subia + linha PowerShell
// vazava como comando do cmd. Causas: Start-Process
// -ArgumentList com aspas escapadas dentro de -Command/for /f
// (argumento com aspas literais, erro escondido) e o kill do
// vigia de subida dentro de if (...) com aspa escapada - o
// cmd desligava as aspas e o ")" dos Ticks fechava o bloco.
{
  const norm311 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const bat311 = norm311("INICIAR-COM-LINK.bat");
  const ps311 = norm311("PUBLICAR-LINK.ps1");
  check("correcao-2.31.1 vigia sobe via -IniciarVigia sem ArgumentList",
    (bat311.match(/-Modo vigia -IniciarVigia/g) || []).length === 1 && // 2.40.16: sub-rotina unica
    !bat311.includes("Start-Process powershell -ArgumentList") &&
    ps311.includes("[switch]$IniciarVigia") &&
    ps311.includes("System.Diagnostics.ProcessStartInfo") &&
    ps311.includes("function Citar-Arg"));
  check("correcao-2.31.1 kill vigia subida fora de bloco sem aspa escapada",
    bat311.includes("if defined VIGIA_SUBIDA_PID call :mata_vigia_subida") &&
    bat311.includes("\n:mata_vigia_subida\n") &&
    !bat311.includes('$ticks=\\"') &&
    !bat311.includes("'{\\\"status\\\"") &&
    bat311.includes("[char]34 + 'status'"));
  check("correcao-2.31.1 vigia loga motivo e nao mata por divergencia",
    ps311.includes("function Log-Vigia") &&
    ps311.includes("primeiro ciclo: paiVivo=") &&
    ps311.includes("ciclo morto {0}/3") &&
    ps311.includes("servidor existe mas nao confirmou") &&
    ps311.includes("Heartbeat fresco prova a janela viva mesmo com ticks") &&
    bat311.includes("Ultimas linhas do log do vigia"));
}

// Correcao 2.31.2: tag v2.31.1 falhou so na integracao no
// Windows (mesmo servidor/teste da 2.31.0 verde = flake de
// tempo). Esperas por condicao + repeticao unica no CI.
{
  const norm312 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const int312 = norm312("testes-integracao.mjs");
  const wf312 = norm312(".github/workflows/publicar-app.yml");
  check("correcao-2.31.2 integracao sem sleep fixo na corrida/data",
    !int312.includes("await sleep(900)") &&
    int312.includes("espera por condicao: hello com Argon2") &&
    int312.includes("position_secs < 120") &&
    int312.includes("position_secs < 230"));
  check("correcao-2.31.2 CI repete integracao uma vez",
    wf312.includes("repetindo uma vez (flake x falha real)") &&
    wf312.includes("falharam nas duas tentativas"));
}

// Pos-2.31.1 (31 itens): servidor/cliente/infra.
{
  const norm231 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const rs231 = norm231("src/main.rs");
  const app231 = norm231("web/app.js");
  const css231 = norm231("web/style.css");
  const sw231 = norm231("web/sw.js");
  const pub231 = norm231("PUBLICAR-VERSAO.mjs");
  const wf231 = norm231(".github/workflows/publicar-app.yml");
  const linkSh231 = norm231("iniciar-com-link.sh");
  const linkBat231 = norm231("INICIAR-COM-LINK.bat");
  check("pos-2.31 servidor revogacao/push/upload/pin/commit",
    rs231.includes("pin_first_grants") &&
    rs231.includes("session_commit_revoked") &&
    rs231.includes("serializacao JSON FORA dela"));
  check("pos-2.31 cliente foco/wakelock/toast/push-ack",
    app231.includes("focusModalInitial") &&
    app231.includes("releaseVoiceWakeLock") &&
    css231.includes("bottom: calc(112px") &&
    sw231.includes('"fst-open-dest-ack"'));
  check("pos-2.31 infra link/vigia/git/shellcheck/coturn",
    linkSh231.includes("GIT_PROXY_COMMAND") &&
    linkBat231.includes(":pid_caminho_exato") &&
    pub231.includes("validar-chave-privada") &&
    wf231.includes("SHELLCHECK_SHA256:") &&
    wf231.includes("previous_filename") &&
    !wf231.includes("docker compose up"));
}

// Pos-2.32.0 (43 itens): servidor/cliente/desktop-infra.
{
  const norm232 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const rs232 = norm232("src/main.rs");
  const app232 = norm232("web/app.js");
  const css232 = norm232("web/style.css");
  const html232 = norm232("web/index.html");
  const sw232 = norm232("web/sw.js");
  const desk232 = norm232("desktop/src-tauri/src/main.rs");
  const pub232 = norm232("PUBLICAR-VERSAO.mjs");
  const ps232 = norm232("PUBLICAR-LINK.ps1");
  const bat232 = norm232("INICIAR-COM-LINK.bat");
  const prep232 = norm232("PREPARAR-GITHUB.bat");
  const cloud232 = norm232("instalar-na-nuvem.sh");
  const compose232 = norm232("docker-compose.yml");
  check("pos-2.32 servidor teto IP/campo futuro/reclaim/presenca",
    rs232.includes("MAX_MSGS_PER_IP_WINDOW: usize = 90") &&
    rs232.includes("deny_unknown_fields") &&
    rs232.includes("device_reclaim_grants") &&
    rs232.includes("presence_broadcast_lock"));
  check("pos-2.32 cliente palco320/dialogo/foco/spoiler/sw",
    app232.includes("dialogQueue") &&
    app232.includes("jumpMessageAriaLabel") &&
    app232.includes("announceHoldMs") &&
    app232.includes("downloadMilestone") &&
    app232.includes("toggleSpoilerEl") &&
    app232.includes("syncAutocompleteSelection") &&
    app232.includes("captureLayoutFocus") &&
    html232.includes('id="toast-live"') &&
    css232.includes("safe-area") &&
    sw232.includes("acked"));
  check("pos-2.32 desktop bandeja/ptt/download",
    !desk232.includes("HWND_MESSAGE") &&
    desk232.includes("ChangeWindowMessageFilterEx") &&
    desk232.includes("ptt_mouse_apertado") &&
    desk232.includes("DOWNLOAD_TETO_BYTES"));
  check("pos-2.32 infra vigia/publicacao/acl/nuvem/faixas",
    ps232.includes("$limiar = if ($Subida) { 90 } else { 180 }") &&
    pub232.includes("conferirLinkRepo") &&
    prep232.includes("restringir-acl-chave") &&
    cloud232.includes("SUDO_UID") &&
    compose232.includes("192.31.196.0-192.31.196.255") &&
    compose232.includes("3fff::/20") &&
    !compose232.includes("--denied-peer-ip=2001::-2001:ffff") &&
    bat232.includes("git_sem_senha") === false);
}


// Pos-2.33.0 (28 itens): servidor/cliente/desktop-infra.
{
  const norm233 = (f) => fs.readFileSync(path.join(dir, f), "utf8").replace(/\r\n/g, "\n");
  const rs233 = norm233("src/main.rs");
  const app233 = norm233("web/app.js");
  const css233 = norm233("web/style.css");
  const pub233 = norm233("PUBLICAR-VERSAO.mjs");
  const bat233 = norm233("INICIAR-COM-LINK.bat");
  const sh233 = norm233("iniciar-com-link.sh");
  const compose233 = norm233("docker-compose.yml");
  const desk233 = norm233("desktop/src-tauri/src/main.rs");
  check("pos-2.33 servidor convite expirado/commit/reclaim/push orfao",
    rs233.includes("expire_invite_sessions") &&
    rs233.includes("participation_commit_blocked") &&
    rs233.includes("DEVICE_RECLAIM_UNBOUND_TTL_MS"));
  check("pos-2.33 cliente jogos/move/foco/mencao/storage/aria",
    app233.includes("mergeExternalSettings") &&
    app233.includes("mentionNameAt") &&
    app233.includes("captureTileFocus") &&
    app233.includes("aria-pressed") &&
    css233.includes("new-messages-btn"));
  check("pos-2.33 infra capabilities/obrigatorios/trava/coturn/desktop",
    pub233.includes("validarCapabilities") &&
    pub233.includes("web/rnnoise.wasm") &&
    bat233.includes("fst-ligacao") &&
    sh233.includes("fst-ligacao") &&
    compose233.includes("--max-bps=1250000") &&
    desk233.includes("GetWindowThreadProcessId"));
}

// Correcao 2.34.1 (tag 2.34.0 falhou no lint shell): a trava
// de instancia nova usava "for tentativa in 1 2 3" sem usar a
// variavel - SC2034 (warning) no shellcheck pinado 0.10.0.
// Convencao da casa: contador sem uso e "_".
{
  const norm341 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const trava341 = (f) => {
    const txt = norm341(f);
    const ini = txt.indexOf("pegar_trava_ligacao()");
    const fim = txt.indexOf("conferir_trava_ligacao()", ini);
    return ini >= 0 && fim > ini ? txt.slice(ini, fim) : "";
  };
  check("correcao-2.34.1 shellcheck SC2034 trava sem variavel morta",
    ["iniciar.sh", "iniciar-com-link.sh"].every((f) => {
      const t = trava341(f);
      return t.includes("for _ in 1 2 3; do") &&
        !t.includes("tentativa");
    }));
}


// Pos-2.34.1 (36 itens): servidor/cliente/desktop-infra.
{
  const norm234 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const rs234 = norm234("src/main.rs");
  const app234 = norm234("web/app.js");
  const css234 = norm234("web/style.css");
  const html234 = norm234("web/index.html");
  const man234 = norm234("web/manifest.webmanifest");
  const pub234 = norm234("PUBLICAR-VERSAO.mjs");
  const ps234 = norm234("PUBLICAR-VERSAO.ps1");
  const vigia234 = norm234("PUBLICAR-LINK.ps1");
  const desk234 = norm234("desktop/src-tauri/src/main.rs");
  const wf234 = norm234(".github/workflows/publicar-app.yml");
  const capObsoleta234 = fs.existsSync(path.join(dir,
    "desktop/src-tauri/capabilities/remote-fst.json"))
    ? norm234("desktop/src-tauri/capabilities/remote-fst.json")
      .includes('"identifier": "remote-fst"')
    : true;
  check("pos-2.34 servidor identidade/auth/flood/push/anexo/turn",
    rs234.includes("new_identity_budget_reserve") &&
    rs234.includes("action_flood_block") &&
    rs234.includes("push_still_allowed") &&
    rs234.includes("legacy_upload_contexts") &&
    rs234.includes("upload_cookie_secure") &&
    rs234.includes("ice_servers_updated") &&
    rs234.includes("strip_js_comments"));
  check("pos-2.34 cliente voltar/inert/atalhos/foco/lightbox",
    app234.includes("handleLayerPopstate") &&
    app234.includes("inertedByModal") &&
    app234.includes("SHORTCUT_RESERVED_CODES") &&
    app234.includes("shortcutComboBlocked") &&
    app234.includes("watchCodeBlocks") &&
    app234.includes("cc_lang_pref") &&
    app234.includes("ice_servers_updated") &&
    html234.includes("lightbox-tools") &&
    css234.includes("any-pointer: coarse") &&
    man234.includes("launch_handler"));
  check("pos-2.34 infra acl/vigia/capability/publicador/desktop",
    ps234.includes("restringir-acl-chave") &&
    vigia234.includes("TokenLigacao") &&
    capObsoleta234 &&
    desk234.includes("registrar_capability_servidor") &&
    desk234.includes("GetSystemDirectoryW") &&
    pub234.includes("CAPABILITY_OBSOLETA") &&
    pub234.includes("100755") &&
    wf234.includes("100755"));
}

// Pos-2.35.0 (30 itens + erro GitHub da tag): servidor/cliente/infra.
{
  const norm235 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const rs235 = norm235("src/main.rs");
  const app235 = norm235("web/app.js");
  const html235 = norm235("web/index.html");
  const man235 = norm235("web/manifest.webmanifest");
  const pub235 = norm235("PUBLICAR-VERSAO.mjs");
  const ps235 = norm235("PUBLICAR-VERSAO.ps1");
  const bat235 = norm235("INICIAR-COM-LINK.bat");
  const desk235 = norm235("desktop/src-tauri/src/main.rs");
  const wf235 = norm235(".github/workflows/publicar-app.yml");
  check("pos-2.35 servidor lexer/orcamento/auth/flood/cookie",
    rs235.includes("strip_lexer_nao_corrompe_regex_nem_divisao") &&
    rs235.includes("identity_persisted") &&
    rs235.includes("v2devagg") &&
    rs235.includes("message_author_id") &&
    rs235.includes("device_tier_sets") &&
    !rs235.includes("if false {"));
  check("pos-2.35 cliente inert-foco/voltar/lightbox/legenda",
    app235.includes("focusReturnCandidate") &&
    app235.includes("mobile-search") &&
    app235.includes("yt.localSuspended") &&
    app235.includes("ytCaptions") &&
    html235.includes("lightbox-zoom-live") &&
    man235.includes("navigate-existing"));
  check("pos-2.35 infra github/taskkill/marcador/capability/cron",
    // Erro da tag v2.35.0: async com Request<'_> precisa Result.
    desk235.includes("-> Result<String, String>") &&
    !/^\s*taskkill\s/m.test(bat235) &&
    bat235.includes('"!TASKKILL_EXE!"') &&
    bat235.includes("MARCADOR_LIDO") &&
    desk235.includes("CAPABILITY_REGISTRO") &&
    desk235.includes("hosts_capability") &&
    pub235.includes("agendarRemocaoObsoleta") &&
    pub235.includes("fonteCapabilities: fonteHead") &&
    ps235.includes("acesPermitidas") &&
    wf235.includes("cronjob"));
}

// Pos-2.35.1 (2.35.2, app nao abria): capability IPv6 escapada,
// setup janela/bandeja antes do que pode falhar, --atualizado.
{
  const desk252 = fs.readFileSync(path.join(dir,
    "desktop/src-tauri/src/main.rs"), "utf8").replace(/\r\n/g, "\n");
  const setup252 = desk252.slice(desk252.indexOf(".setup(|app| {"));
  check("pos-2.35.2 app abre: padrao IPv6 escapado, catch_unwind, janela/bandeja cedo",
    desk252.includes("fn padrao_remote_capability") &&
    desk252.includes("CAPABILITY_RECUSADAS") &&
    desk252.includes("catch_unwind") &&
    desk252.includes("abrindo FST desktop v") &&
    desk252.includes("fn criar_bandeja") &&
    desk252.includes('"--atualizado"') &&
    desk252.includes('.installer_arg("--atualizado")') &&
    !desk252.includes('.expect("erro ao montar o aplicativo FST")') &&
    setup252.indexOf("tentar_criar_bandeja(&handle") <
      setup252.indexOf("registrar_capability_servidor(&handle, &url)") &&
    setup252.indexOf("criar_janela_principal(&handle)") <
      setup252.indexOf("aplicar_autostart(&handle, &cfg, false)"));
}

// Pos-2.35.2 (auditoria app de PC, itens 6/13/17/18/24/25):
// fiacao da suspensao de atalhos, foco/status, prova leve,
// hint do Mouse2, apagar endereco e assinatura com versao.
{
  const norm236 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const js236 = norm236("desktop/src/main.js");
  const html236 = norm236("desktop/src/index.html");
  const css236 = norm236("desktop/src/style.css");
  const build236 = norm236("desktop/src-tauri/build.rs");
  const cap236 = JSON.parse(
    norm236("desktop/src-tauri/capabilities/default.json"));
  const pub236 = norm236("PUBLICAR-VERSAO.mjs");
  const wf236 = norm236(".github/workflows/publicar-app.yml");
  const conf236 = norm236("desktop/src-tauri/tauri.conf.json");
  // Permissoes pinadas no publicador = as do default.json.
  const trechoCap236 = pub236.slice(
    pub236.indexOf("const CAPABILITIES_ESPERADAS"),
    pub236.indexOf("const CAPABILITY_OBSOLETA"));
  const permissoesPub236 = [...trechoCap236.matchAll(/"((?:core:app:)?allow-[a-z-]+)"/g)]
    .map((m) => m[1]).sort();
  check("pos-2.35.2 (6) fiacao suspender: build.rs/capability/publicador/main.js",
    build236.includes('"suspender_atalhos_globais"') &&
    cap236.permissions.includes("allow-suspender-atalhos-globais") &&
    JSON.stringify([...cap236.permissions].sort()) ===
      JSON.stringify(permissoesPub236) &&
    js236.includes(
      'invoke("suspender_atalhos_globais", { suspender: quer })') &&
    js236.includes('suspenderAtalhosPor("captura")') &&
    js236.includes('liberarSuspensaoAtalhos("captura")') &&
    js236.includes('$("server-url").addEventListener("focus"') &&
    js236.includes('suspenderAtalhosPor("endereco")') &&
    js236.includes('$("server-url").addEventListener("blur"') &&
    js236.includes('liberarSuspensaoAtalhos("endereco")') &&
    // fim/cancelar/blur/salvar restauram; rejeicao avisa
    (js236.match(/encerrarCaptura\(/g) || []).length >= 8 &&
    js236.includes("await suspensaoFila;") &&
    js236.includes("Não consegui suspender os atalhos globais") &&
    js236.includes("Não consegui confirmar a restauração dos atalhos"));
  const passoAssinar236 = wf236.slice(
    wf236.indexOf("Assinar instalador (segredo so neste passo)"),
    wf236.indexOf("Gerar latest.json e subir assinatura"));
  check("pos-2.35.2 (25) signer manual com --app-version, sem tauri-action/compose-up",
    passoAssinar236.includes(
      "$versao = $env:TAG_RELEASE.TrimStart('v')") &&
    passoAssinar236.includes("signer sign --app-version $versao") &&
    passoAssinar236.indexOf("$versao =") <
      passoAssinar236.indexOf("signer sign") &&
    (wf236.match(/signer sign/g) || []).length === 1 &&
    !wf236.includes("tauri-action") &&
    !wf236.includes("docker compose up") &&
    conf236.includes('"requireSignedVersion": true'));
  check("pos-2.35.2 (13) foco troca de tela/captura e status de erro a vista",
    js236.includes('$("titulo-config").focus()') &&
    js236.includes('$("btn-abrir-config").focus()') &&
    js236.includes("mostrarCarregando({ foco: false })") &&
    js236.includes("function encerrarCaptura") &&
    js236.includes("const btn = botaoCaptura(campo);") &&
    js236.includes("if (btn) btn.focus();") &&
    js236.includes("el.scrollIntoView({ block: \"nearest\" })") &&
    js236.includes("ultimoStatusErroRolado") &&
    html236.includes('id="titulo-config" tabindex="-1"') &&
    html236.includes('id="status" role="status" aria-live="polite"') &&
    css236.includes("#titulo-config:focus"));
  check("pos-2.35.2 (17) prova leve 1 icone, completa antes de conectar, backoff com teto",
    js236.includes("async function servidorResponde(link, { completa = true } = {})") &&
    js236.includes("servidorResponde(link, { completa: false })") &&
    js236.includes("async function servidorRespondeParaConectar(link)") &&
    js236.includes('return "incompleta";') &&
    js236.includes("Math.min(provaCompletaFalha.espera * 2, 1800000)") &&
    // portao de 1 icone antes dos outros quatro da completa
    js236.indexOf('"/logo.png?t="') < js236.indexOf('"/icon-192.png"') &&
    js236.includes('if (!completa) return true;') &&
    // busca/reprova usam o portao; manual segue completa direta
    js236.includes("await servidorRespondeParaConectar(link)") &&
    js236.includes("await servidorRespondeParaConectar(url)") &&
    js236.includes(
      'url.startsWith("https://") && !(await servidorResponde(url))') &&
    js236.includes("if (tentativa > 8) return 60000;") &&
    js236.includes("if (tentativa > 20) return 120000;") &&
    js236.includes("if (tentativa > 40) return 300000;"));
  check("pos-2.35.2 (18) hint conta a excecao do Mouse2 em voz",
    html236.includes("exceto o Mouse 2") &&
    html236.includes("o clique direito fica bloqueado nos outros programas") &&
    html236.includes("fora de voz, o clique direito") &&
    !html236.includes("bloquear o clique no jogo"));
  check("pos-2.35.2 (24) apagar endereco e salvar avisa e volta p/ busca",
    js236.includes("async function apagarEnderecoSalvo()") &&
    js236.includes('camposMexidos.has("server_url") && !urlNova') &&
    js236.includes("await apagarEnderecoSalvo();") &&
    js236.includes("Endereço apagado e salvo vazio.") &&
    js236.includes("Voltei para a busca automática do link") &&
    js236.includes("param de valer até conectar de novo") &&
    js236.indexOf("async function apagarEnderecoSalvo()") <
      js236.indexOf("tentarLinkAutomatico(buscaLinkGeracao, 1);",
        js236.indexOf("async function apagarEnderecoSalvo()")) &&
    js236.includes("para apagar \" +\n          \"o endereço salvo e voltar à busca automática do link."));
}

// Pos-2.36.0 frente 2 (auditoria app PC itens 1,4,8,9,10,22,
// 23,25,33,35,36,37): updater/instalador/CI smoke/recuperacao.
{
  const norm237 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const desk237 = norm237("desktop/src-tauri/src/main.rs");
  const js237 = norm237("desktop/src/main.js");
  const html237 = norm237("desktop/src/index.html");
  const pub237 = norm237("PUBLICAR-VERSAO.mjs");
  const wf237 = norm237(".github/workflows/publicar-app.yml");
  const conf237 = JSON.parse(norm237("desktop/src-tauri/tauri.conf.json"));
  const smoke237 = norm237(".github/scripts/smoke-instalador.ps1");
  const readme237 = norm237("desktop/README.md");
  check("pos-2.36 frente2 (1) script smoke intacto, fora do CI (2.39.0)",
    smoke237.includes("config vazia (primeira abertura)") &&
    smoke237.includes("localhost sem servidor") &&
    smoke237.includes("tunel salvo") &&
    smoke237.includes("'/S', '/UPDATE'") &&
    smoke237.includes("config.json nao foi preservada") &&
    smoke237.includes("JanelaDoProcesso") &&
    !smoke237.includes("MainWindowHandle") &&
    smoke237.includes("abrindo FST desktop v") &&
    // v2.39.0 (decisao do Rafael): nenhum passo do workflow
    // chama o smoke; bundle de teste e upload seguem.
    !wf237.includes("smoke-instalador.ps1") &&
    !wf237.includes("Smoke do instalador") &&
    wf237.includes("Bundle de teste NSIS") &&
    wf237.includes("Subir instalador p/ release DRAFT") &&
    !wf237.includes("docker compose up") &&
    pub237.includes('".github/scripts/smoke-instalador.ps1"'));
  check("pos-2.36 frente2 (1/25) recuperacao manual x updater x webview2",
    conf237.bundle.windows.allowDowngrades === true &&
    conf237.plugins.updater.allowDowngrades === false &&
    conf237.plugins.updater.requireSignedVersion === true &&
    conf237.bundle.windows.minimumWebview2Version ===
      "120.0.2210.91" &&
    pub237.includes("win.minimumWebview2Version = " +
      "MINIMUM_WEBVIEW2_VERSION;") &&
    pub237.includes("j.plugins.updater.allowDowngrades = false;") &&
    readme237.includes("instale o setup") &&
    readme237.includes("Quem nunca rebaixa é a **atualização automática**"));
  check("pos-2.36 frente2 (4) Enter/Esc nao aceitam atualizacao",
    desk237.includes("OkCancelCustom(\n                seguro, aceitar.clone())") &&
    desk237.includes("blocking_show_with_result()") &&
    desk237.includes("fn dialogo_aceitou") &&
    desk237.includes("dialogo_update_enter_e_esc_nao_aceitam") &&
    html237.includes("Enter no aviso nunca aceita"));
  check("pos-2.36 frente2 (8) download com notificacao e progresso",
    desk237.includes('title("FST — baixando atualização")') &&
    desk237.includes("baixando atualização {versao_progresso}: {pct}%") &&
    desk237.includes("fn definir_aviso_atualizacao_tooltip") &&
    desk237.includes("fn tooltip_bandeja"));
  check("pos-2.36 frente2 (9) pendente reage a adiamento/endereco",
    desk237.includes("fn reagir_atualizacao_apos_config") &&
    desk237.includes("let desligou_adiamento =") &&
    desk237.includes('zerar_estado_voz("endereço do servidor trocado/apagado")') &&
    desk237.includes("disparar_atualizacao_pendente_com(&app, true)") &&
    desk237.includes("havia uma atualização pendente"));
  check("pos-2.36 frente2 (10) reparar valida migrado e rele",
    pub237.includes("function validarConfMigrado(j)") &&
    pub237.includes("meio-preparado") &&
    pub237.includes("validarConfMigrado(tauri);") &&
    pub237.includes("validarConfMigrado(parseJson(ler(TAURI), TAURI));") &&
    pub237.includes("validarConfMigrado(relido);"));
  check("pos-2.36 frente2 (22) escondida adia sempre, rotulo honesto",
    desk237.includes("janela escondida/") &&
    desk237.includes("cfg.update_defer_voice\n                    && em_voz() == Some(true)") &&
    html237.includes("nunca pipoca com a janela escondida") &&
    desk237.includes("o adiamento está desligado: o app fecha"));
  check("pos-2.36 frente2 (23) versao na tela local",
    html237.includes('id="versao-carregando"') &&
    html237.includes('id="versao-config"') &&
    js237.includes("window.__TAURI__.app.getVersion()") &&
    js237.includes("preencherVersaoApp();"));
  check("pos-2.36 frente2 (33) latest-json confere versao do conf",
    pub237.indexOf("if (conf.version !== versao)", 
      pub237.indexOf("function gerarLatestJson")) > -1 &&
    pub237.indexOf("if (conf.version !== versao)",
      pub237.indexOf("function gerarLatestJson")) <
      pub237.indexOf("fs.writeFileSync(saida",
        pub237.indexOf("function gerarLatestJson")));
  check("pos-2.36 frente2 (35) Depois com prazo, notas e tooltip",
    desk237.includes("const DEPOIS_REOFERTA_SECS: u64 = 4 * 60 * 60;") &&
    desk237.includes("fn depois_ainda_cala") &&
    desk237.includes("fn notas_atualizacao_resumo") &&
    desk237.includes("notas_atualizacao_resumo(update.body.as_deref())") &&
    desk237.includes("depois_reoferece_apos_prazo_e_tooltip_mostra") &&
    !desk237.includes("adiada nesta sessão; sem novo aviso"));
  check("pos-2.36 frente2 (36/37) README adiamento e needs irmaos",
    readme237.includes("o botão padrão é o") &&
    readme237.includes("adia aquela versão por algumas horas") &&
    readme237.includes("**Sem smoke no CI**") &&
    wf237.includes(
      "needs: [testes, testes-linux, docker-nuvem, coturn-flags]"));
}

// Pos-2.36 frente1 (2/3/5/6/7/11/15/16/18/19/20/21/24/26/32/34):
// deadlock fechar/Sair, suspensao (navegacao/rate/vigia unica),
// retry bandeja, PTT teclado geracao, hook DBLCLK/NC, Mouse2,
// vigia Explorer respawn, condvar hook, show_main, minimo por
// monitor, config suja/salvar dobra, geometria, a11y tela local.
{
  const normF1 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const deskF1 = normF1("desktop/src-tauri/src/main.rs");
  const jsF1 = normF1("desktop/src/main.js");
  const htmlF1 = normF1("desktop/src/index.html");
  const cssF1 = normF1("desktop/src/style.css");
  check("pos-2.36 frente1 (2) fechar/Sair nao bloqueiam a principal",
    deskF1.includes("static ATALHOS_FLUXO_TRAVA") &&
    deskF1.includes("fn travar_registro_atalhos") &&
    deskF1.includes("let _fluxo = travar_fluxo_atalhos();") &&
    deskF1.includes("capturar_geometria_janela(") &&
    deskF1.includes("salvar_geometria_snapshot(&app, foto)") &&
    deskF1.includes("api.prevent_exit();") &&
    deskF1.includes("tauri::RESTART_EXIT_CODE") &&
    deskF1.includes("pedir_suspensao_atalhos(") &&
    !deskF1.includes("salvar_geometria_janela(window.app_handle());\n                    if let Err(e) = restaurar_atalhos("));
  check("pos-2.36 frente1 (3/5/26) suspensao navega/rate/vigia unica",
    deskF1.includes("fn restaurar_atalhos_apos_navegacao") &&
    deskF1.includes("restaurar_atalhos_apos_navegacao(webview.app_handle())") &&
    deskF1.includes("fn pedir_suspensao_atalhos") &&
    deskF1.includes("pendente_main: Option<(bool, u64)>") && deskF1.includes("pendente_config: Option<(bool, u64)>") &&
    deskF1.includes("fn garantir_vigia_suspensao") &&
    deskF1.includes("fn garantir_trabalhador_suspensao") &&
    !deskF1.includes("fn agendar_restauracao_atalhos") &&
    !deskF1.includes('comando_rate_ok("suspender_atalhos_globais"'));
  check("pos-2.36 frente1 (6/20) retry nao reesconde usando, show confere",
    deskF1.includes("fn decidir_reesconder_retry") &&
    deskF1.includes("ABERTURA_USUARIO_USOU") &&
    deskF1.includes("segundos_desde_ultimo_input") &&
    jsF1.includes("telaLocalUsada") &&
    deskF1.includes("show_main nao trouxe a janela p/ frente") &&
    deskF1.includes("if apareceu {"));
  check("pos-2.36 frente1 (7/15/16/19) PTT geracao, hook DBLCLK/NC, Mouse2, condvar",
    deskF1.includes("static PTT_TECLA_ESTADO") &&
    deskF1.includes("fn ptt_tecla_transicao") &&
    deskF1.includes("fn garantir_vigia_ptt_tecla") &&
    deskF1.includes("fn mapear_mensagem_mouse") &&
    deskF1.includes("mapear_mensagem_mouse(wparam as u32, xbutton)") &&
    deskF1.includes("|| MOUSE2_SUPRIMIDO.load(Ordering::SeqCst)") &&
    deskF1.includes("supressao do Mouse2 pendente limpa junto do soltar fisico") &&
    (deskF1.match(/Item 19: .*trava \+ notify|Item 19: desejo \+ notify/g) || []).length >= 2);
  check("pos-2.36 frente1 (18/21/32) vigia respawn, minimo monitor, geometria",
    deskF1.includes("fn espera_respawn_vigia") &&
    deskF1.includes("GetLastError() == 1410") &&
    deskF1.includes("fn ajustar_minimo_janela") &&
    deskF1.includes("ajustar_minimo_janela(&webview);") &&
    deskF1.includes("fn geometria_ajustada") &&
    deskF1.includes("window_max_x") &&
    deskF1.includes("(280.0..=7680.0).contains(v)"));
  check("pos-2.36 frente1 (11/24/34) captura mouse, config suja, a11y",
    jsF1.includes("aperte o botão do mouse… (Esc cancela)") &&
    jsF1.includes("function atualizarTituloSujo") &&
    jsF1.includes("Trava e botoes desabilitados SINCRONOS") &&
    deskF1.includes("fn confirmar_descartar_config") &&
    deskF1.includes("config_com_alteracoes_pendentes") &&
    htmlF1.includes('id="carregando-estado" role="status"') &&
    htmlF1.includes('aria-describedby="hint-servidor"') &&
    !htmlF1.includes("aria-pressed") &&
    cssF1.includes(":focus-visible") &&
    cssF1.includes("button:disabled"));
}


// Pos-2.37.0 (2.37.1, erro tag #125 + 38 itens app de PC).
{
  const norm237 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const smoke237 = norm237(".github/scripts/smoke-instalador.ps1");
  const wf237 = norm237(".github/workflows/publicar-app.yml");
  const pub237 = norm237("PUBLICAR-VERSAO.mjs");
  const cap237 = norm237("desktop/src-tauri/capabilities/default.json");
  const js237 = norm237("desktop/src/main.js");
  const html237 = norm237("desktop/src/index.html");
  const desk237 = norm237("desktop/src-tauri/src/main.rs");
  const web237 = norm237("web/app.js");
  check("pos-2.37 smoke panic/janela/config/hermetico/diagnostico",
    smoke237.includes("PANIC em") && smoke237.includes("EnumWindows") &&
    smoke237.includes("PastaDiagnostico") &&
    smoke237.includes("[::1]:3000") &&
    !wf237.includes("upload-artifact") &&
    !wf237.includes("smoke-instalador.ps1") &&
    pub237.includes("notas-release") &&
    cap237.includes("core:app:allow-version") &&
    pub237.includes('"core:app:allow-version"'));
  check("pos-2.37 tela local versao/redirect/captura/status",
    js237.includes("Versão não identificada") &&
    js237.includes("opaqueredirect") &&
    html237.includes('id="anuncio-captura"') &&
    js237.includes('"ja-aberta"') && web237.includes('"ja-aberta"') &&
    !js237.includes("started === false") &&
    !web237.includes("started === false"));
  check("pos-2.37 nucleo suspensao/updater/ptt/logs",
    desk237.includes("fn cancelar_pendente") &&
    desk237.includes("pendente_config") &&
    desk237.includes('StatusVerificacao::JaAberta => "ja-aberta"') &&
    desk237.includes("fn sanitizar_args_log") &&
    desk237.includes("async fn set_voice_state") &&
    desk237.includes("-> Result<String, String>"));
}

// Pos-2.37.1 frente A (2.38.0 itens 1-6,13,14,22,23,25-29):
// updater ponta a ponta no CI, retomada com smoke, tela
// local provada, hermetico sem vazar, descarte antes de
// instalar, dialogos informativos sem travar/empilhar,
// matar arvore, download cancelavel com clamp, notes
// reais, status honestos, gating, validacao estrita,
// metadados, mesma versao no .bat, notas sem silencio.
{
  const norm238 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const desk238 = norm238("desktop/src-tauri/src/main.rs");
  const js238 = norm238("desktop/src/main.js");
  const web238 = norm238("web/app.js");
  const html238 = norm238("desktop/src/index.html");
  const pub238 = norm238("PUBLICAR-VERSAO.mjs");
  const wf238 = norm238(".github/workflows/publicar-app.yml");
  const smoke238 = norm238(".github/scripts/smoke-instalador.ps1");
  const e2e238 = norm238(".github/scripts/smoke-updater-e2e.ps1");
  const nov238 = norm238("NOVIDADES.md");
  const conf238 = JSON.parse(
    norm238("desktop/src-tauri/tauri.conf.json"));
  const bat238 = fs.readFileSync(
    path.join(dir, "desktop/COMPILAR-APP.bat"), "utf8");

  check("pos-2.37.1 frenteA (1) updater E2E chave sintetica local",
    e2e238.includes("signer generate --ci") &&
    e2e238.includes("dangerousInsecureTransportProtocol") &&
    e2e238.includes("127.0.0.1") &&
    e2e238.includes("signer sign --app-version") &&
    e2e238.includes("GET /latest\\.json") &&
    e2e238.includes("--atualizado") &&
    e2e238.includes("Get-FileHash") &&
    !e2e238.includes("secrets.") &&
    !wf238.includes("smoke-updater-e2e.ps1") &&
    pub238.includes('".github/scripts/smoke-updater-e2e.ps1"'));
  check("pos-2.37.1 frenteA (2) retomada ja_publicada confere e promove (sem smoke, 2.39.0)",
    !wf238.includes("Smoke do instalador ja publicado") &&
    wf238.includes("--dir release-estado --clobber") &&
    wf238.includes("conferir-release $versao") &&
    wf238.includes("steps.estado.outputs.ja_publicada != 'true'") &&
    wf238.includes("needs.compilar.outputs.ja_publicada == 'true'") &&
    !wf238.includes("Retomada ja_publicada pula"));
  check("pos-2.37.1 frenteA (3) tela local viva e Configuracoes",
    desk238.includes("tela local inicializou (janela") &&
    desk238.includes("versao_tela") &&
    desk238.includes("abertura_pede_configuracoes") &&
    desk238.includes('"--configuracoes"') &&
    js238.includes('invoke("get_config", { versaoTela: versao })') &&
    smoke238.includes(
      "tela local inicializou (janela main, versao $Versao)") &&
    smoke238.includes(
      "tela local inicializou (janela config, versao $Versao)") &&
    smoke238.includes("function Abrir-Configuracoes") &&
    smoke238.includes("'--configuracoes'"));
  check("pos-2.37.1 frenteA (4) hermetico ate fechar, resposta falha",
    smoke238.includes("idempotente") &&
    smoke238.includes("if (-not $script:ProxySalvo)") &&
    smoke238.includes(
      "if (-not ($cenarioOk -and $Opcoes.ManterAberto))") &&
    smoke238.includes("hermetico vazou") &&
    !smoke238.includes("apesar do proxy morto -- a rede real pode"));
  check("pos-2.37.1 frenteA (5) descarte antes de instalar",
    desk238.includes("fn confirmar_descartar_para_instalar") &&
    desk238.includes("Descartar e instalar") &&
    desk238.includes("Voltar e salvar") &&
    desk238.includes("alteracoes_pendentes_alguma_janela") &&
    desk238.indexOf("confirmar_descartar_para_instalar(app") <
      desk238.indexOf("update.install(&bytes)") &&
    html238.includes("nada é descartado em silêncio"));
  check("pos-2.37.1 frenteA (6) informativos coalescem sem travar",
    desk238.includes("fn mostrar_dialogo_informativo") &&
    desk238.includes("fn fechar_dialogo_por_titulo") &&
    desk238.includes("fn fechar_dialogo_informativo_para_decisao") &&
    desk238.includes("mostrar_dialogo_info_atualizacao") &&
    // so o coalescedor chama blocking_show puro
    (desk238.match(/\.blocking_show\(\)/g) || []).length === 1);
  check("pos-2.37.1 frenteA (13) downgrade mata arvore",
    smoke238.includes("function Matar-Arvore") &&
    smoke238.includes("taskkill.exe /PID") &&
    smoke238.includes("Matar-Arvore $proc") &&
    !smoke238.includes("$proc.Kill()"));
  check("pos-2.37.1 frenteA (14) download clamp/cancelar/honesto",
    desk238.includes("fn progresso_download_pct") &&
    desk238.includes(".min(100)") &&
    desk238.includes("fn cancelar_download_atualizacao") &&
    desk238.includes('"cancelar-download"') &&
    desk238.includes("Cancelar download da atualização") &&
    html238.includes("Cancelar download da atualização") &&
    html238.includes("dá para cancelar pelo menu da bandeja"));
  check("pos-2.37.1 frenteA (22) notes reais do NOVIDADES.md",
    nov238.includes("## v2.38.4") &&
    pub238.includes("function novidadesDaVersao") &&
    pub238.includes("notes: novidadesDaVersao(versao, true)") &&
    pub238.includes("novidadesDaVersao(versao, true);") &&
    !pub238.includes("Nova versao do aplicativo FST. Quem ja tem") &&
    pub238.includes('"NOVIDADES.md"'));
  check("pos-2.37.1 frenteA (23) status honestos tela local/pagina",
    desk238.includes('RateLimitCurto => "rate-limit-curto"') &&
    desk238.includes('AguardandoAviso => "aguardando-aviso"') &&
    desk238.includes('BaixadaAguardando =>') &&
    !desk238.includes('Pendente => "pendente"') &&
    js238.includes('"rate-limit-curto"') &&
    js238.includes('"aguardando-aviso"') &&
    js238.includes('"baixada-aguardando"') &&
    !js238.includes('"pendente":') &&
    web238.includes('"aguardando-aviso"') &&
    !web238.includes('"pendente":'));
  check("pos-2.37.1 frenteA (25) gating bat dispara, README nao",
    wf238.includes(".*\\.bat") &&
    wf238.includes("'^desktop/.*\\.md$'") &&
    wf238.includes("Item 25 (2.38.0)"));
  check("pos-2.37.1 frenteA (26) validarSegurancaTauri estrito",
    pub238.includes('JSON.stringify(["nsis"])') &&
    pub238.includes('JSON.stringify(["PortugueseBR"])') &&
    pub238.includes("endpoints com endereco repetido") &&
    pub238.includes('j.bundle.targets = ["nsis"];') &&
    pub238.includes('languages: ["PortugueseBR"]') &&
    conf238.bundle.targets.length === 1 &&
    conf238.bundle.windows.nsis.languages[0] === "PortugueseBR");
  check("pos-2.37.1 frenteA (27) publisher/copyright/FileVersion",
    conf238.bundle.publisher === "FST" &&
    conf238.bundle.copyright === "© FST" &&
    pub238.includes('"publisher", "copyright"') &&
    pub238.includes('j.bundle.publisher = "FST";') &&
    smoke238.includes("CompanyName") &&
    smoke238.includes("LegalCopyright") &&
    smoke238.includes("FileVersion do exe"));
  check("pos-2.37.1 frenteA (28) COMPILAR-APP mesma versao CRLF",
    bat238.includes("ja esta instalada neste PC") &&
    bat238.includes("so instala versao MAIOR") &&
    bat238.includes("CONTINUA_MESMA") &&
    bat238.includes("\r\n") &&
    !/(?<!\r)\n/.test(bat238));
  // Tag #128 (2.37.1): job testes, passo cargo test do app
  // falhou com 3 erros de compilacao no main.rs novo (main
  // verde era deduplicacao: commit da tag pula). Regressao:
  check("tag128 cargo test compila (3 erros main.rs)",
    !desk238.includes(
      "VOZ_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst)\n                        {\n                            return Ok(());") &&
    desk238.includes("get_webview_window(window.label())") &&
    desk238.includes(
      "let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool"));
  check("pos-2.37.1 frenteA (29) falha leitura body barra promocao",
    wf238.includes("Nao consegui ler as notas da release") &&
    wf238.includes("nao promovo sem conferir as instrucoes") &&
    !wf238.includes("if ($LASTEXITCODE -eq 0 -and\n              \"$corpoAtual\""));
  // Frente B (2.38.0): bandeja/PTT/atalhos pos-2.37.1.
  check("pos-2.37.1 frenteB (7) reabrir reposiciona fora da tela",
    desk238.includes("fn reposicao_janela_fora_da_tela") &&
    desk238.includes("fn garantir_janela_na_tela") &&
    desk238.includes("garantir_janela_na_tela(app, &window)") &&
    desk238.includes("janela_na_tela(app, &window)"));
  check("pos-2.37.1 frenteB (8) Explorer sem icone recria bandeja",
    desk238.includes("mostrar o icone falhou") &&
    desk238.includes("remove_tray_by_id") &&
    desk238.includes("BANDEJA_CRIADA.store(false"));
  check("pos-2.37.1 frenteB (9) PTT confirmado/retry/reconcilia",
    desk238.includes("fn decidir_reenvio_ptt_pagina") &&
    desk238.includes("confirmar_ptt_pagina") &&
    desk238.includes("reaplicar_ptt_pagina(webview.app_handle(), true)") &&
    web238.includes('invoke("confirmar_ptt_pagina"'));
  check("pos-2.37.1 frenteB (18) soltar preventivo por fonte",
    desk238.includes("enum FontePtt") &&
    desk238.includes("FontePtt::Mouse") &&
    desk238.includes("FontePtt::Tecla") &&
    !desk238.includes(
      'soltar_ptt_preventivo(app, "hook do mouse encerrou")'));
  check("pos-2.37.1 frenteB (19) suspensao sem aviso espurio",
    desk238.includes("let inalterados = antigo.map") &&
    desk238.includes("ATALHOS_PENDENTE_VALIDACAO") &&
    desk238.includes("atalho não registrou"));
  check("pos-2.37.1 frenteB (20) duplicado/ocupado nao grava morto",
    desk238.includes("fn decidir_reversao_atalho") &&
    desk238.includes("fn atalho_duplicado") &&
    desk238.includes("nada foi salvo") &&
    js238.includes("já está em uso para"));
  check("pos-2.37.1 frenteB (21) flag descarte one-shot, hide conferido",
    desk238.includes("let fechar_confirmado = CONFIG_FECHAR_CONFIRMADO") &&
    desk238.includes(".swap(false, std::sync::atomic::Ordering::SeqCst)") &&
    desk238.includes("esconder falhou"));
  check("pos-2.37.1 frenteB (31) NumpadEqual com VK",
    desk238.includes('"NumpadEqual" => 0x92'));
  check("pos-2.37.1 frenteB (33) retry nao reesconde lendo",
    desk238.includes("fn uso_na_abertura") &&
    desk238.includes("idle < 120") &&
    js238.includes('"wheel"'));
  check("pos-2.37.1 frenteB (34) vigia validada e nome derivado",
    desk238.includes("fn nomes_vigia") &&
    desk238.includes("fn remetente_vigia_valido") &&
    desk238.includes("imagem_processo_igual") &&
    !desk238.includes(
      'let nome_classe: Vec<u16> = "FstTaskbarWatcher\\0"'));
  check("pos-2.37.1 frenteB (35) bandeja sem pagina avisa, config persiste",
    desk238.includes("fn acao_voz_bandeja") &&
    desk238.includes("ainda não conectado") &&
    desk238.includes("config_width") &&
    desk238.includes("salvar_geometria_config_snapshot"));
  check("pos-2.37.1 frenteB (36) tooltip dedupe/coalescido",
    desk238.includes("TOOLTIP_APLICADO") &&
    desk238.includes("fn agendar_aplicar_tooltip_bandeja") &&
    desk238.includes("agendar_aplicar_tooltip_bandeja(app)"));
  // Frente C (2.38.0): orcamentos/gesto/presenca/log/health.
  const srv238 = norm238("src/main.rs");
  const cap238 = norm238("desktop/src-tauri/capabilities/default.json");
  const build238 = norm238("desktop/src-tauri/build.rs");
  check("pos-2.37.1 frenteC (10/11) download bytes+clique",
    desk238.includes("DOWNLOAD_BYTES_POR_MINUTO") &&
    desk238.includes("DOWNLOAD_BYTES_SESSAO") &&
    desk238.includes("fn reservar_bytes_download") &&
    desk238.includes("fn reconciliar_bytes_download") &&
    desk238.includes("fn consumir_intencao_download") &&
    desk238.includes("download recusado sem clique") &&
    desk238.includes("isTrusted") &&
    desk238.includes("registrar_gesto_usuario") &&
    build238.includes('"registrar_gesto_usuario"') &&
    cap238.includes("allow-registrar-gesto-usuario") &&
    pub238.includes("allow-registrar-gesto-usuario"));
  check("pos-2.37.1 frenteC (12) suspensao teto+coalesce",
    desk238.includes("SUSPENSAO_TETO_CONTINUO_SECS") &&
    desk238.includes("SUSPENSAO_RESFRIAMENTO_SECS") &&
    desk238.includes("fn prazo_suspensao") &&
    desk238.includes("fn suspensao_pedido_coalescivel") &&
    desk238.includes("suspensao_pedido_coalescivel(janela, suspender)"));
  check("pos-2.37.1 frenteC (15/41) presenca rate+sessao+consumidor",
    desk238.includes("PRESENCA_RECHECAGEM_MIN_SECS") &&
    desk238.includes("fn presenca_identica") &&
    desk238.includes("fn processos_da_sessao") &&
    desk238.includes("ProcessIdToSessionId") &&
    desk238.includes("fn presenca_tem_consumidor") &&
    desk238.includes("presenca_tem_consumidor(&app)"));
  check("pos-2.37.1 frenteC (16) icone IHDR antes decode+CORS prova",
    js238.includes("pngDimensoesConfere(bytes, tamanho, tamanho)") &&
    js238.includes("Sequencial, nao paralelo") &&
    srv238.includes("ACCESS_CONTROL_ALLOW_ORIGIN") &&
    srv238.includes("fn com_cors_prova"));
  check("pos-2.37.1 frenteC (17) externo sem gesto backoff",
    desk238.includes("EXTERNO_SEM_GESTO_POR_MINUTO") &&
    desk238.includes("EXTERNO_SEM_GESTO_SESSAO") &&
    desk238.includes("fn externo_decidir") &&
    desk238.includes("gesto_recente()"));
  check("pos-2.37.1 frenteC (24) tela local sem shim nao morre",
    js238.includes("ponteTauriOk") &&
    js238.includes("Recarregar a tela") &&
    !js238.includes("const invoke = window.__TAURI__.core.invoke;") &&
    desk238.includes("ponte do aplicativo indisponivel"));
  check("pos-2.37.1 frenteC (30) autostart tipo respeitado",
    desk238.includes("REG_EXPAND_SZ_TIPO") &&
    desk238.includes("fn expandir_variaveis_ambiente") &&
    desk238.includes("manuais_nao_atuais") &&
    desk238.includes("entrada manual no HKCU preservada"));
  check("pos-2.37.1 frenteC (32) connect reverte sem navegar",
    desk238.includes("reverter_endereco") &&
    desk238.includes("voltei p/ o endereço salvo anterior") &&
    desk238.includes("endereco_anterior"));
  check("pos-2.37.1 frenteC (37/38) log coalesce+mascara",
    desk238.includes("fn decidir_linha_log") &&
    desk238.includes("fn mascarar_log") &&
    desk238.includes("fst-desktop.log.2") &&
    !desk238.includes("destination.display()") &&
    !desk238.includes("-> {path:?}"));
  check("pos-2.37.1 frenteC (39/40/42) download conferido honesto",
    desk238.includes("fn arquivo_download_conferido") &&
    desk238.includes("placeholder_modificado") &&
    desk238.includes("fn nome_download_exibicao") &&
    desk238.includes("fn texto_pasta_download") &&
    desk238.includes("pasta de downloads nao encontrada"));
  check("pos-2.37.1 frenteC (43) CSP estreitada",
    conf238.app.security.csp.includes("frame-src 'none'") &&
    conf238.app.security.csp.includes("worker-src 'none'") &&
    conf238.app.security.csp.includes("media-src 'none'") &&
    !conf238.app.security.csp.includes("img-src 'self' data:"));
  check("pos-2.37.1 frenteC (44) orcamento central comandos",
    desk238.includes("fn orcamento_comando_ok") &&
    desk238.includes("fn custo_comando_ipc") &&
    desk238.includes("orcamento de comandos do aplicativo esgotado"));
  check("pos-2.37.1 frenteC (45) health JSON real",
    desk238.includes("fn corpo_health_ok") &&
    js238.includes("function corpoHealthOk") &&
    js238.includes("JSON.parse(corpo)") &&
    !js238.includes('corpo.replace(/\\s+/g, "")'));
  check("pos-2.37.1 frenteC (46) poda sessao",
    js238.includes("function podarOrigensSemCors") &&
    js238.includes("ORIGENS_SEM_CORS_TETO") &&
    desk238.includes("CAPABILITY_TETO_AVISADO") &&
    desk238.includes("Poda periodica (item 46)"));
  // Correcao GitHub v2.38.0 tag #131: o teste de reposicao
  // esperava clamp com 120px visiveis (limiar 160x80) e o
  // cfg(windows) deslocado impedia rodar a suite fora do
  // Windows. Trava os dois p/ nao voltar.
  check("pos-2.38 correcao tag131 reposicao+cfg vigia",
    desk238.includes("1700.0, 900.0, 800.0, 600.0") &&
    desk238.includes("assert_eq!((x, y), (560.0, 220.0))") &&
    desk238.includes("#[cfg(windows)]\nfn vigiar_bandeja_explorer") &&
    desk238.includes("trim_start_matches(['\\\\', '/'])") &&
    !desk238.includes("#[cfg(windows)]\n/// Espera entre respawns"));
  // Correcao GitHub v2.38.2 tag #134: InstallLocation do
  // NSIS vem ENTRE ASPAS e o smoke morria em 7s; log de
  // abertura usava CARGO_PKG_VERSION (E2E nunca provava a
  // variante B); prevencao estrutural conferir-ci-local.
  const ciLocal = norm238("conferir-ci-local.mjs");
  check("pos-2.38.1 correcao tag134 InstallLocation+versao log+CI local",
    smoke238.includes("Trim().Trim('\"')") &&
    desk238.includes("handle.package_info().version") &&
    !desk238.includes('env!("CARGO_PKG_VERSION")') &&
    ciLocal.includes("cargo test desktop") &&
    ciLocal.includes("x86_64-pc-windows-gnu") &&
    ciLocal.includes("copia CRLF") &&
    ciLocal.includes("SO no Windows/GitHub") &&
    pub238.includes('"conferir-ci-local.mjs"'));
  // Correcao GitHub v2.38.2 tag #137: smoke lia o log sem
  // FileShare.Delete e bloqueava o rename da rotacao
  // (log 1,36 MB nao girou, artefato de diagnostico provou).
  check("pos-2.38.2 correcao tag137 FileShare.Delete+retry girar",
    smoke238.includes("[IO.FileShare]'ReadWrite, Delete'") &&
    e2e238.includes("[IO.FileShare]'ReadWrite, Delete'") &&
    // 2.40.0 item 19: retry curto (3 tentativas), nao 0,9s.
    desk238.includes("for tentativa in 0..3") &&
    desk238.includes("LOG_TETO_BYTES - 16 * 1024") &&
    smoke238.includes("window_phys_w - 920.0"));
  // Correcao GitHub v2.38.3 tag #141: autostart criado so
  // no HKLM (plugin Dynamic em processo elevado no runner)
  // e o smoke exigia HKCU. App grava HKCU direto e limpa a
  // duplicada HKLM; assert do smoke continua HKCU.
  check("pos-2.38.3 correcao tag141 autostart HKCU direto",
    desk238.includes("fn gravar_autostart_hkcu") &&
    desk238.includes("gravar_autostart_hkcu(&exe)") &&
    desk238.includes('entrada.nome == "FST" && entrada.atual(exe)') &&
    desk238.includes("tem_canonica") &&
    smoke238.includes("$_.Hive -eq 'HKCU'") &&
    smoke238.includes("Desinstalar|Uninstall") &&
    !smoke238.includes('"_?=') &&
    !e2e238.includes('"_?='));
  // pos-2.38.4 tag144: smoke tardio (16m) -- Matar-App
  // matava uninstall.exe e nao rematava relancado, UIA
  // transitoria matava instalador, poll desinstalar sem
  // pasta vazia, hash upgrade x relancamento.
  check("pos-2.38.4 tag144 smoke tardio+autostart canonico",
    smoke238.includes("$_.Path -eq $script:ExeApp") &&
    smoke238.includes("quietoDesde") &&
    smoke238.includes("ultimoProgresso") &&
    smoke238.includes("AddSeconds(180)") &&
    smoke238.includes("reinstalar p/ downgrade") &&
    desk238.includes("RegCreateKeyW") &&
    desk238.includes("tem_canonica(&exe)"));
  // Prevencao pos-2.38.4 (auditoria cenarios nunca
  // rodados + conferir local): E2E tinha o MESMO
  // InstallLocation com aspas da tag 2.38.1 (morte certa
  // no primeiro E2E), downgrade interativo nunca clicava
  // o desinstalador filho (120s queimados), prazo do
  // dialogo curto p/ check adiado, timeouts de job
  // menores que a soma dos passos, e o conferir local
  // dava verde com aviso (lint PowerShell sem rodar).
  const wfPrev238 = norm238(".github/workflows/publicar-app.yml");
  check("pos-2.38.4 prevencao E2E aspas+interativo+conferir fail-closed",
    e2e238.includes("([string]$reg.InstallLocation).Trim().Trim") &&
    !/= \$reg\.InstallLocation\s*$/m.test(e2e238) &&
    e2e238.includes("AddSeconds(600)") &&
    e2e238.includes("WOW6432Node") &&
    e2e238.includes("taskkill.exe /PID") &&
    smoke238.includes("IsOffscreen") &&
    smoke238.includes("$porTitulo") &&
    (wfPrev238.match(/timeout-minutes: 120/g) || []).length >= 2 &&
    !wfPrev238.includes("timeout-minutes: 180") &&
    ciLocal.includes("--permitir-avisos") &&
    ciLocal.includes("avisos sem --permitir-avisos") &&
    ciLocal.includes("asserts estaticos dos smoke") &&
    ciLocal.includes("web/rnnoise-worklet.js") &&
    ciLocal.includes("blocos pwsh inline") &&
    ciLocal.includes("cargo check servidor alvo Windows") &&
    ciLocal.includes("npm ci --dry-run"));
  // Tag 2.38.6 #149: smoke tardio de novo (16m20) e a API
  // so mostrava exit 1 -- causa presa no artefato. Falhar
  // vira anotacao ::error, instalacao espera estabilizar
  // (pai NSIS x filho), residuo estavel falha nomeando.
  check("pos-2.38.6 tag149 smoke anotacao+estavel+residuo",
    smoke238.includes("::error title=Smoke instalador FST::") &&
    e2e238.includes("::error title=Smoke updater E2E FST::") &&
    smoke238.includes("instalacao nao estabilizou") &&
    smoke238.includes("residuo estavel ha 45s") &&
    smoke238.includes("-Force -File") &&
    smoke238.includes("[char]0xF3") &&
    smoke238.includes("levou "));
  // Tag 2.38.8 #156: nenhuma anotacao ::error saiu (so
  // exit 1) -- excecao fora do Falhar (corrida de leitura
  // de log/config) ou anotacao longa demais descartada.
  // Catch global nomeia etapa+excecao+linha, Falhar
  // trunca a anotacao e as leituras tem retry.
  check("pos-2.38.8 tag156 catch anotacao+retry leitura",
    smoke238.includes("EtapaAtual") &&
    smoke238.includes("SMOKE FALHOU:*") &&
    smoke238.includes("Substring(0, 900)") &&
    e2e238.includes("Substring(0, 900)") &&
    smoke238.includes("catch [IO.IOException]"));
}

// v2.39.0 (decisao do Rafael): smoke do instalador e do
// updater E2E fora do CI, publicar direto como antes.
// Trava a remocao E o que ficou: testes, bundle, assinatura,
// conferencia/promocao e retomada ja_publicada intactos.
{
  const norm239 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const wf239 = norm239(".github/workflows/publicar-app.yml");
  const nov239 = norm239("NOVIDADES.md");
  const ci239 = norm239("conferir-ci-local.mjs");
  check("v2.39.0 sem smoke no CI, resto intacto",
    !wf239.includes("smoke-instalador.ps1") &&
    !wf239.includes("smoke-updater-e2e.ps1") &&
    !wf239.includes("Smoke do") &&
    !wf239.includes("smoke-fst-diagnostico") &&
    !wf239.includes("upload-artifact") &&
    wf239.includes("Bundle de teste NSIS (sem assinar, sem publicar)") &&
    wf239.includes("Compilar instalador NSIS (sem assinar)") &&
    wf239.includes("Assinar instalador (segredo so neste passo)") &&
    wf239.includes("Conferir release completa e promover a latest") &&
    wf239.includes("needs: [testes, testes-linux, docker-nuvem, coturn-flags]") &&
    wf239.includes("ja_publicada") &&
    nov239.includes("## v2.39.0") &&
    ci239.includes("Sem smoke no CI desde a v2.39.0"));
}


// v2.40.0: auditoria pos-2.39.0, 35 itens do app de PC.
{
  const norm240 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const desk240 = norm240("desktop/src-tauri/src/main.rs");
  const cargo240 = norm240("desktop/src-tauri/Cargo.toml");
  const hook240 = norm240("desktop/src-tauri/installer-hooks.nsh");
  const pub240 = norm240("PUBLICAR-VERSAO.mjs");
  const app240 = norm240("web/app.js");
  const idx240 = norm240("web/index.html");
  const main240 = norm240("desktop/src/main.js");
  const css240 = norm240("desktop/src/style.css");
  const html240 = norm240("desktop/src/index.html");
  const wf240 = norm240(".github/workflows/publicar-app.yml");
  const nov240 = norm240("NOVIDADES.md");
  check("v2.40.0 (1/2/5-8) teclado observador, VAD sem PTT",
    !desk240.includes("RegisterHotKey(") &&
    !cargo240.includes("global-shortcut") &&
    desk240.includes("WH_KEYBOARD_LL") &&
    desk240.includes("ptt_ativo") &&
    desk240.includes("aplicar_ptt_mouse") &&
    idx240.includes("continua digitando normalmente em qualquer programa") &&
    app240.includes("shortcutCommonKeyWarning") &&
    app240.includes("pttAtivo: settings.mode"));
  check("v2.40.0 (3/4/11/33/34) instalador espera+marcador+cache",
    hook240.includes("NSIS_HOOK_PREINSTALL") &&
    hook240.includes("PassiveMode") &&
    hook240.includes("IfFileExists") &&
    pub240.includes('"installer-hooks.nsh"') &&
    pub240.includes("3e4cb0e3af9c9522d4ab40c83d3d1a8dc959179227142b1e9276a832bd7a6957") &&
    desk240.includes("atualizacao-tentativa.json") &&
    desk240.includes("atualizacao-baixada.bin") &&
    desk240.includes("preparar_saida_para_instalar") &&
    !desk240.includes("reinicia sozinho"));
  check("v2.40.0 (9/10/15/20-24) token, mascara, download, IPC",
    desk240.includes("__FST_TOKEN_SESSAO__") &&
    desk240.includes("token_ipc_ok") &&
    desk240.includes("eq_ignore_ascii_case") &&
    desk240.includes(".fst-parcial-") &&
    desk240.includes("ORCAMENTO_COMANDOS_LOCAIS") &&
    desk240.includes('"cab"') && desk240.includes('"xnk"') &&
    desk240.includes("url.username()"));
  check("v2.40.0 (6/7/12-14/26/27) janelinha e pagina alinhadas",
    main240.includes("CAPTURA_RESERVADAS") &&
    main240.includes("motivoRecusaCaptura") &&
    main240.includes("unhandledrejection") &&
    desk240.includes("atalhos_manuais") &&
    app240.includes("shortcutCaptureRenewTimer") &&
    app240.includes("localPttDown") &&
    app240.includes("globalPttDown") &&
    css240.includes("forced-colors") &&
    html240.includes('id="carregando-detalhe" aria-live="polite"'));
  check("v2.40.0 (16-19/25/28-32/35) webview, presenca, bandeja",
    desk240.includes("on_permission_request") &&
    desk240.includes("zoom_hotkeys_enabled(true)") &&
    desk240.includes("webview-config") &&
    desk240.includes("SESSION eq") &&
    !desk240.includes('"/v", "/fo"') &&
    desk240.includes("timestamp_legivel") &&
    desk240.includes("config_maximized") &&
    desk240.includes("ITEM_BANDEJA_MUTAR") &&
    desk240.includes("fora de voz") &&
    main240.includes("document.hidden"));
  check("v2.40.0 sem smoke no CI e novidades presentes",
    !wf240.includes("smoke-instalador.ps1") &&
    !wf240.includes("smoke-updater-e2e.ps1") &&
    nov240.includes("## v2.40.0"));
}

// v2.40.1: trava presa com porta livre (cmd do terminal ocioso
// apos Ctrl+C, dono ausente/corrompido, PID reutilizado).
{
  const norm401 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const bats401 = ["INICIAR.bat", "INICIAR-COM-LINK.bat"]
    .map(norm401);
  check("v2.40.1 trava velha reclamada nos dois .bat",
    bats401.every((b) =>
      b.includes("Get-NetTCPConnection -LocalPort") &&
      b.includes("ParentProcessId='+$d[0]") &&
      b.includes("$idade -gt 15") &&
      b.includes("$p.Name -ne 'cmd.exe'") &&
      b.includes("Trava de uma ligacao anterior liberada") &&
      b.includes("TRAVA_TENT! GEQ 6") &&
      b.includes(".lock e clique de novo")));
  const shs401 = ["iniciar.sh", "iniciar-com-link.sh"].map(norm401);
  check("v2.40.1 trava orfa sem dono reclamada nos .sh",
    shs401.every((s) =>
      s.includes("stat -f %m") && s.includes("-le 15")));
  check("v2.40.1 novidades presentes",
    norm401("NOVIDADES.md").includes("## v2.40.1"));
}

// v2.40.2: LIGAR-FST fechando ao relancar (vigia orfao +
// CloseMainWindow no console compartilhado).
{
  const norm402 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const bats402 = ["INICIAR.bat", "INICIAR-COM-LINK.bat"].map(norm402);
  const vigia402 = norm402("PUBLICAR-LINK.ps1");
  check("v2.40.2 sem CloseMainWindow em bat/ps1",
    bats402.every((b) => !b.includes(".CloseMainWindow()")) &&
    !vigia402.includes(".CloseMainWindow()"));
  check("v2.40.2 token fail-closed e reconferido antes de matar",
    vigia402.includes("FAIL-CLOSED (2.40.2)") &&
    vigia402.includes("Token reconferido antes de QUALQUER morte") &&
    vigia402.includes("conhost.exe"));
  check("v2.40.2 trava exclui conhost/OpenConsole",
    bats402.every((b) => b.includes("$filho.Name -ne 'conhost.exe'") &&
      b.includes("$filho.Name -ne 'OpenConsole.exe'")));
  check("v2.40.2 trava sem bloco/goto-em-bloco",
    bats402.every((b) => b.includes(":trava_pegou") &&
      b.includes(":trava_espera") &&
      !b.includes("ParentProcessId=$($d[0])")));
  check("v2.40.2 novidades presentes",
    norm402("NOVIDADES.md").includes("## v2.40.2"));
}

// v2.40.4: ping oval, tela congelada apos parar, volume visivel
// da transmissao e aviso de eco correto por superficie.
{
  const norm404 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app404 = norm404("web/app.js");
  const css404 = norm404("web/style.css");
  // parar a tela: anuncio sem tela + trilha remota muda ("live")
  const clsStop = classifyRemoteVideoStreams(
    [{ id: "tela", alive: true }], {},
    { camId: null, screenId: "tela" }, { announced: true });
  const clsPre = classifyRemoteVideoStreams(
    [{ id: "tela", alive: true }], {},
    { camId: null, screenId: null }, { announced: false });
  const clsCamStop = classifyRemoteVideoStreams(
    [{ id: "cam", alive: true }, { id: "tela", alive: true }],
    { tela: "screen" }, { camId: "cam", screenId: "tela" },
    { announced: true });
  check("v2.40.4 tela parada nao vira quadro congelado",
    clsStop.screenId === null && clsStop.unknownIds.length === 0 &&
    clsPre.unknownIds.join() === "tela" &&
    clsCamStop.screenId === "tela" && clsCamStop.camId === null &&
    clsCamStop.unknownIds.length === 0 &&
    app404.includes("t.presenceScreen || t.presenceCamera") &&
    app404.includes("prevScreenAudioId") &&
    app404.includes("detachAudio(peer, \"screen\")"));
  check("v2.40.4 bolinha de ping nao estica no ocupante",
    css404.includes(":not(.quality-dot)") &&
    css404.includes(".occupant > .quality-dot { flex: 0 0 9px;") &&
    !css404.includes(
      ".occupant > span:not(.occ-icons):not(.occ-ice-warn) {"));
  check("v2.40.4 volume da transmissao visivel p/ quem assiste",
    app404.includes("data-screen-volume") &&
    app404.includes("screen-volume-control") &&
    app404.includes("setScreenVolume(el.dataset.peer") &&
    css404.includes(".tile-foot .screen-volume-control"));
  check("v2.40.4 eco: sistema inteiro x aba, sem promessa falsa",
    screenEchoWarning(true, "monitor").includes("PC inteiro") &&
    screenEchoWarning(true, "window").includes("mesmo de fone") &&
    screenEchoWarning(true, "browser") === "" &&
    screenEchoWarning(false, "monitor") === "" &&
    app404.includes('selfBrowserSurface: "exclude"') &&
    app404.includes("displaySurface"));
  const desk404 = norm404("desktop/src-tauri/src/main.rs");
  check("v2.40.4 Sobre verifica manual igual a bandeja",
    desk404.includes("if gesto_recente() {") &&
    desk404.includes(
      "executar_verificacao_atualizacao(app, true).await") &&
    app404.includes('inv("registrar_gesto_usuario"'));
  const lanc404 = ["INICIAR.bat", "INICIAR-COM-LINK.bat",
    "iniciar.sh", "iniciar-com-link.sh"].map(norm404);
  check("v2.40.4 lancador nao abre navegador sem opt-in",
    lanc404.every((b) => b.includes("FST_ABRIR_NAVEGADOR")) &&
    !lanc404[1].includes('\nstart "" "http://localhost:%PORTA%"'));
  check("v2.40.4 novidades presentes",
    norm404("NOVIDADES.md").includes("## v2.40.4"));
}

// v2.40.5: hover no palco nao encolhe a tela; ⋯ do quadro
// focado abre o menu sem desfocar a grade.
{
  const norm405 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app405 = norm405("web/app.js");
  const css405 = norm405("web/style.css");
  check("v2.40.5 reserva dos controles constante no hover",
    app405.includes('setProperty("--stage-controls-h", h + "px")') &&
    !app405.includes("(visible ? h : 0)") &&
    app405.includes("reserva sempre a altura cheia"));
  check("v2.40.5 rodape do quadro nao foca/desfoca a grade",
    app405.includes('closest(".tile-foot,input,button:not(.tile-focus-btn),.tname")') &&
    css405.includes(".tile > .tile-foot { z-index: 6; }"));
  check("v2.40.5 janela sem eco da voz da sala",
    app405.includes('windowAudio: "window"') &&
    app405.includes("restrictOwnAudio: true") &&
    screenEchoWarning(true, "window").includes("mesmo de fone") &&
    screenEchoWarning(true, "browser") === "" &&
    screenEchoWarning(false, "window") === "");
  check("v2.40.5 RNNoise forte padrao ligado p/ todos",
    app405.includes("noiseStrong: true,") &&
    app405.includes("noiseStrongDefault405") &&
    app405.includes("settings.noiseStrong = true;"));
  check("v2.40.5 login lembrado neste aparelho",
    app405.includes('fstStorage.getItem("fst-dono-senha")') &&
    app405.includes('fstStorage.setItem("fst-dono-senha", plan.donoSenha)') &&
    !app405.includes('fstSessionStorage.setItem("fst-dono-senha"'));
  check("v2.40.5 YouTube de outro nao abre direto",
    app405.includes("ytWatching: false,") &&
    app405.includes("isNewVideo && !prevVideoId") &&
    app405.includes("só abre se você clicar em Assistir"));
  check("v2.40.5 playlist do YouTube na fila",
    norm405("src/main.rs").includes("parse_youtube_playlist_id") &&
    norm405("src/main.rs").includes("parse_yt_playlist_feed") &&
    norm405("src/main.rs").includes("feeds/videos.xml?playlist_id="));
  check("v2.40.5 setinha do FST abre menu do servidor",
    app405.includes("openServerMenu") &&
    norm405("web/index.html").includes('aria-label="Menu do servidor"'));
  check("v2.40.5 painel admin abre na visao geral",
    app405.includes('openAdmin("overview")') &&
    app405.includes('typeof tab === "string"'));
  check("v2.40.5 icone YouTube nao some a tela",
    app405.includes("openYt(false)") &&
    app405.includes("focusCenter || !voice.channelId"));
  check("v2.40.5 novidades presentes",
    norm405("NOVIDADES.md").includes("## v2.40.5"));
}

// v2.40.7: login lembrado pelo aplicativo (link do tunel
// roda a cada ligacao e o localStorage da origem nova nasce
// vazio — nome/senha/dono eram digitados toda vez).
{
  const norm407 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app407 = norm407("web/app.js");
  const desk407 = norm407("desktop/src-tauri/src/main.rs");
  // link novo: tudo local vazio, o do app completa
  const restaurado = loginAppRestorePlan(
    { nick: "", senha: "", donoSenha: "", pin: "" },
    { nick: "rfl", senha: "s1", donoSenha: "d1", pin: "1234" });
  check("v2.40.7 link novo restaura nome/senha/dono do app",
    restaurado.nick === "rfl" && restaurado.senha === "s1" &&
    restaurado.donoSenha === "d1" && restaurado.pin === "1234");
  // mesmo apelido local sem senha: completa so o que falta
  const parcial = loginAppRestorePlan(
    { nick: "RFL", senha: "", donoSenha: "local", pin: "" },
    { nick: "rfl", senha: "s1", donoSenha: "d1", pin: "" });
  check("v2.40.7 mesmo apelido completa campo vazio sem atropelar",
    parcial.senha === "s1" && parcial.donoSenha === "local");
  // apelido local diferente manda; app vazio nao restaura
  check("v2.40.7 apelido local diferente nao e atropelado",
    loginAppRestorePlan({ nick: "bia", senha: "x" },
      { nick: "rfl", senha: "s1" }) === null &&
    loginAppRestorePlan({ nick: "" }, { nick: "" }) === null &&
    loginAppRestorePlan({ nick: "" }, null) === null);
  // welcome confirmado: dono so grava se entrou como dono;
  // dono recusado limpa; sem pin no apelido, pin guardado sai
  const donoOk = confirmedLoginSavePlan(
    { name: "rfl", isOwner: true, hasPin: true,
      senhaRequired: true, donoEnabled: true },
    { senha: "s1", donoSenha: "d1", pinCode: "1234" }, null);
  check("v2.40.7 welcome de dono grava nome/senha/dono/pin",
    donoOk.nick === "rfl" && donoOk.senha === "s1" &&
    donoOk.donoSenha === "d1" && donoOk.pin === "1234");
  const donoRecusado = confirmedLoginSavePlan(
    { name: "rfl", isOwner: false, hasPin: false,
      senhaRequired: false, donoEnabled: true },
    { senha: "velha", donoSenha: "errada", pinCode: "9999" }, null);
  check("v2.40.7 dono recusado limpa e senha nao confirmada nao mexe",
    donoRecusado.donoSenha === "" && donoRecusado.pin === "" &&
    donoRecusado.senha === null);
  check("v2.40.7 pagina restaura antes do hello e grava no welcome",
    app407.includes("appLoginRestorePending") &&
    app407.includes('invoke("get_login_salvo"') &&
    app407.includes('invoke("save_login_salvo"') &&
    app407.includes("saveLoginNoApp(confirmedLoginSavePlan(") &&
    app407.includes('if (state.donoSenha) $("dono-input").value'));
  check("v2.40.7 app guarda login fora da origem, amarrado ao servidor",
    desk407.includes("login-salvo.json") &&
    desk407.includes("fn mesclar_login_salvo") &&
    desk407.includes("allow-get-login-salvo") &&
    desk407.includes("allow-save-login-salvo") &&
    desk407.includes("login_app_permitido") &&
    norm407("desktop/src-tauri/build.rs")
      .includes('"get_login_salvo"'));
  check("v2.40.7 novidades presentes",
    norm407("NOVIDADES.md").includes("## v2.40.7"));
}

// v2.40.8: clicar em Entrar com a janela preenchida nao
// fazia nada (hello automatico ja mandado bloqueava o
// clique; socket conectando sem prazo deixava janela morta).
{
  const norm408 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app408 = norm408("web/app.js");
  check("v2.40.8 clique Entrar sempre age ou avisa",
    enterClickPlan(1, false) === "hello" &&
    enterClickPlan(0, false) === "wait" &&
    enterClickPlan(null, false) === "connect" &&
    app408.includes("sendHello(true)") &&
    app408.includes('setEnterBusy(true, "Conectando ao servidor…")') &&
    app408.includes("O servidor não respondeu. Reconectando…"));
  check("v2.40.8 novidades presentes",
    norm408("NOVIDADES.md").includes("## v2.40.8"));
}


// v2.40.9: Assistir preso em "conectando" (4 contas no mesmo PC),
// clique que as vezes nao fazia nada e opcao sempre usar GPU.
{
  const norm409 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app409 = norm409("web/app.js");
  const html409 = norm409("web/index.html");
  const css409 = norm409("web/style.css");
  // oferta fora de stable entra na fila (nao colide consigo mesma)
  check("v2.40.9 oferta serializada por peer",
    offerDecision({ makingOffer: false, signalingState: "stable" }) === "offer" &&
    offerDecision({ makingOffer: true, signalingState: "stable" }) === "queue" &&
    offerDecision({ makingOffer: false, signalingState: "have-local-offer" }) === "queue" &&
    app409.includes("function queueOffer(peer)") &&
    app409.includes("peer.negotiationPending = true") &&
    app409.includes('setLocalDescription({ type: "rollback" })'));
  // pendente recupera em degraus, nunca conectando p/ sempre
  check("v2.40.9 assistir pendente recupera em degraus",
    pendingWatchRecoveryPlan({ pendingMs: 1000, hasStream: false, sinceRecreateMs: 999999 }) === "request" &&
    pendingWatchRecoveryPlan({ pendingMs: 7000, hasStream: false, sinceRecreateMs: 999999 }) === "force-request" &&
    pendingWatchRecoveryPlan({ pendingMs: 13000, hasStream: false, sinceRecreateMs: 999999 }) === "recreate" &&
    pendingWatchRecoveryPlan({ pendingMs: 13000, hasStream: false, sinceRecreateMs: 1000 }) === "force-request" &&
    pendingWatchRecoveryPlan({ pendingMs: 99999, hasStream: true, sinceRecreateMs: 999999 }) === "none" &&
    app409.includes("recreatePeer(peer, true)") &&
    app409.includes("force: true"));
  // trilha com id que nao casa com o anuncio nao e descartada
  const clsMismatch = classifyRemoteVideoStreams(
    [{ id: "sintetico", alive: true }], { anunciado: "screen" },
    { camId: null, screenId: null }, { announced: true });
  const clsMismatchCam = classifyRemoteVideoStreams(
    [{ id: "sintetico", alive: true }], { anunciado: "camera" },
    { camId: null, screenId: null }, { announced: true });
  check("v2.40.9 trilha sem id casado vira a tela anunciada",
    clsMismatch.screenId === "sintetico" &&
    clsMismatchCam.camId === "sintetico");
  // clique: watch_state antes do pedido + pointerdown com dedupe
  const idxSync = app409.indexOf("layout.pendingWatch.add(el.dataset.peer);");
  const trecho = app409.slice(idxSync, idxSync + 600);
  check("v2.40.9 clique sinaliza assistir antes de pedir trilha",
    trecho.indexOf("syncWatchState();") >= 0 &&
    trecho.indexOf("syncWatchState();") <
      trecho.indexOf("requestStreamsFrom(el.dataset.peer, true);") &&
    app409.includes('watchBtn.addEventListener("pointerdown"') &&
    app409.includes("layout.lastWatchActionAt") &&
    css409.includes(".tile.not-watching .tile-avatar-slot"));
  // GPU: desligado por padrao, H.264 na frente so quando ligado
  const codecs = [
    { mimeType: "video/VP8" }, { mimeType: "video/rtx" },
    { mimeType: "video/H264" }, { mimeType: "video/VP9" },
  ];
  check("v2.40.9 GPU desligado por padrao, H.264 primeiro ligado",
    gpuCodecOrder(codecs, false).map((c) => c.mimeType).join() ===
      "video/VP8,video/rtx,video/H264,video/VP9" &&
    gpuCodecOrder(codecs, true)[0].mimeType === "video/H264" &&
    gpuCodecOrder(codecs, true).length === 4 &&
    app409.includes("alwaysGpu: false") &&
    app409.includes("applyGpuCodecPreferencesAll(true)") &&
    html409.includes('id="set-always-gpu"') &&
    html409.includes("Sempre usar GPU"));
  // soundboard: sons proprios so do dono, todos ouvem
  const normSounds = normalizeCustomSounds([
    { id: "abc-1", name: " Meu som ", url: "/uploads/up-1" },
    { id: "abc-1", name: "dup", url: "/uploads/up-2" },
    { id: "x", name: "mau", url: "https://evil.example/a.mp3" },
    { id: "../x", name: "mau2", url: "/uploads/up-3" },
    null,
  ]);
  check("v2.40.9 sons proprios normalizados sem url externa",
    normSounds.length === 1 && normSounds[0].name === "Meu som" &&
    customSoundCheck({ name: "a.mp3", size: 1000 }, 3).ok &&
    !customSoundCheck({ name: "a.wav", size: 1000 }, 3).ok &&
    !customSoundCheck({ name: "a.mp3", size: 3 * 1024 * 1024 }, 3).ok &&
    !customSoundCheck({ name: "a.mp3", size: 1000 }, 11).ok &&
    soundboardLabel("custom:abc-1", normSounds) === "🎵 Meu som" &&
    soundboardLabel("buzina", normSounds).includes("Buzina") &&
    app409.includes('action: "add_sound"') &&
    app409.includes('action: "remove_sound"') &&
    app409.includes("createDynamicsCompressor") &&
    html409.includes('id="sb-add"') &&
    norm409("src/main.rs").includes('"add_sound" =>') &&
    norm409("src/main.rs").includes("custom_sounds"));
  check("v2.40.9 novidades presentes",
    norm409("NOVIDADES.md").includes("## v2.40.9"));
}

// v2.40.10: opcoes no perfil, volume no soundboard, tela preta
{
  const norm410 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app410 = norm410("web/app.js");
  const html410 = norm410("web/index.html");
  check("v2.40.10 opcoes salvas no perfil do servidor",
    app410.includes('event: "settings_update"') &&
    app410.includes("applyProfileSettingsFromWelcome(state.profile)") &&
    app410.includes("scheduleProfileSettingsSync()") &&
    norm410("src/main.rs").includes('"settings_update" =>') &&
    norm410("src/main.rs").includes("sanitize_profile_settings"));
  check("v2.40.10 volume dentro do soundboard",
    html410.includes('id="sb-volume"') &&
    html410.includes("Volume do soundboard") &&
    app410.includes('syncSoundboardVolumeUi()') &&
    app410.includes('$("sb-volume").addEventListener("input"'));
  check("v2.40.10 assistir sobrevive a soluco e tela preta recupera",
    app410.includes("layout.watchingScreens.add(el.dataset.peer)") &&
    app410.includes("blackScreenRecoveryPlan({") &&
    app410.includes('vid.addEventListener("canplay"'));
  check("v2.40.10 icone bandeja mute deafen",
    norm410("desktop/src-tauri/src/main.rs")
      .includes("icone_bandeja_com_estado")
    && norm410("desktop/src-tauri/src/main.rs")
      .includes("aplicar_icone_bandeja_voz(&app,"));
  check("v2.40.10 painel voz discord setinhas sem barra baixo",
    html410.includes('id="btn-mic-options"') &&
    html410.includes('id="btn-deafen-options"') &&
    html410.includes('id="device-options-panel"') &&
    !html410.includes('id="stage-controls"') &&
    html410.indexOf('id="vc-soundboard"') <
      html410.indexOf('id="user-panel"') &&
    app410.includes("openDeviceOptions(\"mic\"") &&
    app410.includes("openDeviceOptions(\"speaker\""));
  check("v2.40.10 tela cheia ao lado do Parar",
    app410.includes('class="tile-more-btn tile-fs-btn"') &&
    app410.includes('el.querySelector("[data-fs]")') &&
    app410.indexOf("data-unwatch") <
      app410.indexOf("tile-fs-btn"));
  check("v2.40.10 assistir youtube nao desfaz clique + pisca volta",
    app410.includes("userOpened = false") &&
    app410.includes("applyYtState(yt.server, true, false, true)") &&
    app410.includes("o click que sobra do pointerdown no Assistir"));
  check("v2.40.10 novidades presentes",
    norm410("NOVIDADES.md").includes("## v2.40.10"));
}

// v2.40.11: opcao escolhida (PTT Mouse 5) nao se perde —
// pendencia persistida + confirmacao do servidor + envio
// velho nao sobrescreve o perfil
{
  const norm411 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app411 = norm411("web/app.js");
  check("v2.40.11 opcoes com pendencia e confirmacao",
    app411.includes("fst-settings-dirty-at") &&
    app411.includes('case "settings_saved"') &&
    app411.includes("flushProfileSettingsSync()") &&
    norm411("src/main.rs").includes('"settings_saved"') &&
    norm411("src/main.rs").includes("clean_at < saved_at"));
  check("v2.40.11 novidades presentes",
    norm411("NOVIDADES.md").includes("## v2.40.11"));
}

// v2.40.12 itens 5+7: codigo pessoal p/ todo mundo (opcoes
// trancadas sem codigo, sem barrar entrada) + diagnostico
// seguro de um clique
{
  const norm412 = (f) => fs.readFileSync(path.join(dir, f), "utf8")
    .replace(/\r\n/g, "\n");
  const app412 = norm412("web/app.js");
  const srv412 = norm412("src/main.rs");
  const desk412 = norm412("desktop/src-tauri/src/main.rs");
  check("v2.40.12 plano codigo pessoal/opcoes trancadas",
    pinSetupPlan(false, false).needed === true &&
    pinSetupPlan(false, false).settingsLocked === true &&
    pinSetupPlan(true, false).needed === false &&
    pinSetupPlan(false, true).needed === false &&
    app412.includes('case "settings_locked"') &&
    app412.includes("state.settingsLocked") &&
    srv412.includes("profile_settings_unlocked") &&
    srv412.includes('"pin_setup_needed"') &&
    srv412.includes('"settings_locked"'));
  const diag = montarDiagnostico({
    geradoEm: "27/12/2026 12:00", apelido: "Bia",
    versaoApp: "v2.40.12", versaoServidor: "v2.40.12",
    ambiente: "aplicativo de PC", conectado: true,
    autenticado: true, temCodigo: true, opcoesTrancadas: false,
    emVoz: true, pares: 2, estadosPares: "connected=2",
    modoEntrada: "apertar-para-falar", teclaPtt: "Mouse 5",
    erros: ["falhou senha=segredo123 em https://abc.trycloudflare.com/x"],
    logApp: "linha ok\ncapability https://palavra.trycloudflare.com C:\\Users\\bia\\Downloads",
    // plantados: allowlist nao pode deixar passar
    senha: "segredo123", pinCode: "meucodigo", donoSenha: "dono123",
    deviceSecret: "tokensecreto", iceServers: "turn:u:p@host",
    micId: "mic-secreto",
  });
  check("v2.40.12 diagnostico allowlist sem segredos",
    diag.includes("Apelido: Bia") &&
    diag.includes("Mouse 5") &&
    diag.includes("linha ok") &&
    !diag.includes("segredo123") &&
    !diag.includes("meucodigo") &&
    !diag.includes("dono123") &&
    !diag.includes("tokensecreto") &&
    !diag.includes("turn:u:p") &&
    !diag.includes("mic-secreto") &&
    !diag.includes("trycloudflare.com/x") &&
    !diag.includes("palavra") &&
    !diag.includes("\\bia\\"));
  check("v2.40.12 mascara diagnostico",
    !mascararDiagnostico("token=abc123 Bearer xyz789").includes("abc123") &&
    !mascararDiagnostico("token=abc123 Bearer xyz789").includes("xyz789") &&
    mascararDiagnostico("versao v2.40.12 ok").includes("v2.40.12"));
  check("v2.40.12 destino diagnostico dono",
    donoParaDiagnostico({ users: [{ name: "Rafa", is_owner: true }],
      me: "Bia", isOwner: false }) === "Rafa" &&
    donoParaDiagnostico({ users: [], ownerName: "Rafa",
      me: "Bia", isOwner: false }) === "Rafa" &&
    donoParaDiagnostico({ users: [{ name: "Rafa", is_owner: true }],
      me: "Rafa", isOwner: true }) === "" &&
    donoParaDiagnostico({ users: [], me: "Bia",
      isOwner: false }) === "");
  check("v2.40.12 botoes diagnostico + log desktop",
    app412.includes('id="about-diag-send"') &&
    app412.includes('id="about-diag-copy"') &&
    app412.includes('id="about-diag-download"') &&
    app412.includes("ler_log_diagnostico") &&
    desk412.includes("fn ler_cauda_log_dir") &&
    desk412.includes("allow-ler-log-diagnostico") &&
    norm412("desktop/src-tauri/build.rs")
      .includes('"ler_log_diagnostico"') &&
    srv412.includes('"owner_name"'));
  check("v2.40.12 novidades presentes",
    norm412("NOVIDADES.md").includes("## v2.40.12"));
  // v2.40.13: vigia nao subia sem log (27-28/12) e link nao
  // respondia sem causa. Sinal na primeira linha, lancamento
  // confirmado, reserva visivel, erro capturado, DNS x resto.
  const vigia413 = norm412("PUBLICAR-LINK.ps1");
  const linkBat413 = norm412("INICIAR-COM-LINK.bat");
  check("v2.40.13 vigia sinal de vida + confirmado + reserva",
    vigia413.includes("processo comecou pid=") &&
    vigia413.indexOf("processo comecou pid=") <
      vigia413.indexOf("$ErrorActionPreference") &&
    vigia413.includes("Confirmar-VigiaFilho") &&
    vigia413.includes("Lancar-VigiaFilho $true") &&
    vigia413.includes("SetError") &&
    vigia413.includes("ERRO FATAL") &&
    linkBat413.includes("vigia-lancar-") &&
    linkBat413.includes('call :saneia_pid LV_PID') &&
    linkBat413.includes("LINK_CURL_ERRO") &&
    linkBat413.includes("DNS DESTE PC") &&
    norm412("NOVIDADES.md").includes("## v2.40.13"));
  // v2.40.14: -PaiPid sem valor utilizavel matava o vigia
  // nas duas tentativas (28/12). PIDs saneados no .bat
  // (TryParse via ambiente, 0 se vazio/sujo, entre aspas,
  // recomputados no :sobe_vigia) e tolerantes no .ps1
  // (texto -> numero, 0 se invalido, nunca recusa o
  // parametro inteiro).
  const vigia414 = norm412("PUBLICAR-LINK.ps1");
  const linkBat414 = norm412("INICIAR-COM-LINK.bat");
  check("v2.40.14 vigia PaiPid saneado e tolerante",
    vigia414.includes("[string]$PaiPid") &&
    vigia414.includes("[string]$ServidorPid") &&
    vigia414.includes("[string]$TunelPid") &&
    vigia414.includes("[string]$Porta") &&
    vigia414.includes("TryParse($brutoPid.Trim()") &&
    !vigia414.includes("[int]$PaiPid") &&
    linkBat414.includes('call :saneia_pid PAI_PID') &&
    linkBat414.includes('call :saneia_pid SERVIDOR_PID') &&
    linkBat414.includes('call :saneia_pid TUNEL_PID') &&
    linkBat414.includes('-PaiPid "!PAI_PID_ARG!"') &&
    linkBat414.includes('-ServidorPid "!LV_SERVIDOR_PID!"') &&
    linkBat414.includes('-TunelPid "!LV_TUNEL_PID!"') &&
    linkBat414.includes("paiPidArg=") &&
    norm412("NOVIDADES.md").includes("## v2.40.14"));
  // v2.40.15: ligacao travada no passo 3/6 - filho escondido
  // herdava o stdout do lancador e o for /f esperava o cano
  // fechar (sessao inteira); captura do pai via CIM/WMI sem
  // timeout travava igual com WMI engasgado.
  check("v2.40.15 passo 3 nao trava (cano do filho + sem CIM/WMI)",
    vigia414.includes("RedirectStandardOutput = $true") &&
    vigia414.includes("RedirectStandardError = $true") &&
    vigia414.includes("RedirectStandardInput = $true") &&
    vigia414.includes("SetOut($script:SaidaVigia)") &&
    !linkBat414.includes("CreateToolhelp32Snapshot") &&
    !linkBat414.includes("Get-WmiObject") &&
    norm412("NOVIDADES.md").includes("## v2.40.15"));
  // v2.40.16: passo 3 travou de novo com a 2.40.15 - a
  // hipotese do cano nao bastava; toda chamada PowerShell
  // sincrona do passo 3 (GUID, captura do pai, saneamento,
  // lancamento via for /f) era travamento sem timeout.
  // Agora: passo 3 sem PowerShell sincrono, lancador em
  // segundo plano com resultado em arquivo e TIMEOUT DURO
  // de 20s no .bat (mata a arvore e degrada sem vigia de
  // subida, seguindo a ligacao); captura do pai dentro do
  // lancador; link pelo ambiente e validado no .ps1.
  const bat416 = norm412("INICIAR-COM-LINK.bat");
  const ps416 = norm412("PUBLICAR-LINK.ps1");
  const passo3 = bat416.slice(bat416.indexOf("[passo 3/6]"),
    bat416.indexOf("[passo 4/6]"));
  check("v2.40.16 passo 3 timeout duro e degrada sem vigia",
    !passo3.includes("for /f \"delims=\" %%P in ('powershell") &&
    !passo3.includes("CreateToolhelp32Snapshot") &&
    !passo3.includes("NewGuid") &&
    bat416.includes(":lanca_vigia_timeout") &&
    bat416.includes("LV_ESPERA! GEQ 20") &&
    bat416.includes("TIMEOUT 20s") &&
    bat416.includes("seguindo sem ele") &&
    bat416.includes("-ResultadoArquivo") &&
    ps416.includes("[string]$ResultadoArquivo") &&
    ps416.includes("Gravar-Resultado") &&
    ps416.includes("FST_LINK_ESPERADO_ENV") &&
    ps416.includes("captura do pai falhou") &&
    norm412("NOVIDADES.md").includes("## v2.40.16"));
  const bat417 = norm412("INICIAR-COM-LINK.bat");
  check("v2.40.17 tunel http2 tcp e borda ipv4",
    bat417.includes("--protocol http2 --edge-ip-version 4") &&
    bat417.includes("call :confirma_link 20") &&
    norm412("NOVIDADES.md").includes("## v2.40.17"));
  const ps418 = norm412("PUBLICAR-LINK.ps1");
  check("v2.40.18 vigia arquivos unicos e servidor pela porta",
    bat417.includes("LV_LANCAMENTO=!RANDOM!") &&
    bat417.includes("vigia-resultado-!LOG_SUFIXO!-!LV_LANCAMENTO!") &&
    !bat417.includes('> "ferramentas\\vigia-lancar-out-!LOG_SUFIXO!.log"') &&
    ps418.includes("function Adotar-ServidorPorPorta") &&
    ps418.includes("servidor adotado pela porta") &&
    ps418.includes("function Ler-TextoCompartilhado") &&
    ps418.includes("FileShare]::ReadWrite") &&
    norm412("NOVIDADES.md").includes("## v2.40.18"));
  const bat419 = norm412("INICIAR-COM-LINK.bat");
  check("v2.40.19 tunel nao confirmado recria ate 4x",
    bat419.includes(":tunel_tenta") &&
    bat419.includes("TUNEL_TENTATIVA! GEQ 4") &&
    bat419.includes("goto tunel_tenta") &&
    bat419.includes("TUNEL_LOG_SUFIXO=!LOG_SUFIXO!-t!TUNEL_TENTATIVA!") &&
    bat419.includes("call :mata_tunel_orfao") &&
    bat419.includes("recriando o tunel") &&
    bat419.indexOf('if "!LINK_OK!"=="1" goto tunel_pronto') <
      bat419.indexOf("MANDE PARA OS AMIGOS") &&
    norm412("NOVIDADES.md").includes("## v2.40.19"));
  const psReserva = norm412("PUBLICAR-LINK.ps1");
  const deskReserva = norm412("desktop/src/main.js");
  check("pos-2.40.19 tunel reserva pinggy/localhost.run",
    bat419.includes(":tunel_reserva") &&
    bat419.includes("x:https+free@a.pinggy.io") &&
    bat419.includes("nokey@localhost.run") &&
    bat419.includes("IdentitiesOnly=yes") &&
    bat419.includes("call :confirma_link 15") &&
    bat419.includes("goto reserva_falhou") &&
    bat419.indexOf("TUNEL_TENTATIVA! GEQ 4 goto tunel_reserva") <
      bat419.indexOf("MANDE PARA OS AMIGOS") &&
    psReserva.includes("[string]$TunelExe") &&
    psReserva.includes("pinggy\\.link") &&
    psReserva.includes("lhr\\.life") &&
    deskReserva.includes(".pinggy.link") &&
    deskReserva.includes(".lhr.life"));
  check("2.40.21 prova leve e prazo do tunel reserva",
    deskReserva.includes("tunelReserva ? 60000 : 12000") &&
    deskReserva.includes('["/icon-192.png", 192], ["/apple-touch-icon.png", 180]') &&
    !deskReserva.includes('["/icon-maskable-512.png", 512]') &&
    norm412("NOVIDADES.md").includes("## v2.40.21"));
  // Regressao 2.40.22: hostProva usava `parsed` fora do try
  // (ReferenceError na tela procurando servidor). Executa a
  // funcao real extraida, com dependencias dubladas.
  const iniProva = deskReserva.indexOf("function corpoHealthOk");
  const fimProva = deskReserva.indexOf("// Portao das tentativas repetidas");
  let provaReservaOk = false, provaNormalOk = false, provaInvalidaOk = false;
  try {
    const fabricaProva = new Function(
      "origemSemCorsConhecida", "comPrazoFetch", "urlFinalConfere",
      "cancelarCorpo", "lerTextoComTeto", "origensSemCors",
      "fetchComTimeout", "marcarOrigemSemCors", "iconeProva",
      deskReserva.slice(iniProva, fimProva) +
        "\nreturn servidorResponde;");
    const prova = fabricaProva(
      () => true, async () => false, () => true, () => {},
      async () => "{}", new Set(),
      async () => ({ type: "opaque", ok: false }), () => {},
      async () => true);
    provaReservaOk = await prova("https://abc.app.lhr.life");
    provaNormalOk = await prova("https://abc.trycloudflare.com");
    provaInvalidaOk = (await prova("nao-e-url")) === false;
  } catch { /* ReferenceError cai aqui e reprova abaixo */ }
  check("2.40.22 servidorResponde sem parsed fora do try",
    iniProva >= 0 && fimProva > iniProva &&
    provaReservaOk && provaNormalOk && provaInvalidaOk &&
    !deskReserva.includes("const hostProva = parsed.hostname") &&
    norm412("NOVIDADES.md").includes("## v2.40.22"));
  check("2.40.23 Tailscale Funnel endereco fixo com fallback",
    bat419.includes("call :tenta_tailscale") &&
    bat419.includes("'funnel','--bg','%PORTA%'") &&
    bat419.includes('if not "!TS_ESTADO!"=="Running"') &&
    bat419.indexOf("call :tenta_tailscale") < bat419.indexOf(":tunel_tenta") &&
    deskReserva.includes('".ts.net"]') &&
    norm412("NOVIDADES.md").includes("## v2.40.23"));
  check("2.40.24 Tailscale sem silencio e sem link nao confirmado",
    bat419.includes("Conferindo o Tailscale") &&
    bat419.includes('C:\\Program Files\\Tailscale\\tailscale.exe') &&
    norm412("acha-tailscale.ps1").includes("Win32_Service") &&
    norm412("acha-tailscale.ps1").includes("tailscale-ipn.exe") &&
    bat419.includes("Tailscale nao encontrado") &&
    bat419.includes("login\\.tailscale\\.com") &&
    bat419.includes('if defined LINK if not "!LINK_OK!"=="1" set "LINK="') &&
    !bat419.includes('set "LINK=!LINK_CF!"') &&
    norm412("NOVIDADES.md").includes("## v2.40.24"));
  const achaTs = norm412("acha-tailscale.ps1");
  check("2.40.25 cmd nao quebra no Tailscale e janela nao fecha calada",
    bat419.includes('cmd /c call "%~f0" %*') &&
    bat419.includes('if not "!LIGAR_COD!"=="0"') &&
    bat419.includes("call :acha_tailscale_ps") &&
    bat419.includes('-File "acha-tailscale.ps1"') &&
    !bat419.includes("-replace '^\\\"") &&
    achaTs.includes("Win32_Service") &&
    achaTs.includes("tailscale-ipn.exe") &&
    (norm412("PUBLICAR-VERSAO.mjs").match(/"acha-tailscale\.ps1"/g) || []).length >= 2 &&
    norm412("NOVIDADES.md").includes("## v2.40.25"));
}

console.log(`\nRESULTADO: ${passed} passaram, ${failed} falharam`);
process.exit(failed ? 1 : 0);
