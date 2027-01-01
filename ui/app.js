/* Aster Agent — Tauri 2 presentation layer.
   No filesystem or network access from JavaScript: all work is done by Rust commands. */
(() => {
  'use strict';

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const I18N = {
    en: {
      settings: 'Settings', newSession: 'New session', history: 'History', context: 'Context',
      workspace: 'Workspace', offlineNote: 'SQLite history · workspace-scoped file tools',
      welcome: 'Offline agent, ready',
      welcomeSub: 'Workspace-scoped file tools, strict 4096-token context budget, and approval before every write.',
      chipInspect: 'Inspect project', chipAnalyze: 'Analyze files', chipEndpoint: 'Local endpoint',
      placeholder: 'Ask, or request a file action… (Enter to send, Shift+Enter for a new line)',
      send: 'Send', stop: 'Stop', budgetNote: '4096-token hard limit', pendingApprovals: 'Pending approvals',
      provider: 'Provider', ollama: 'Ollama / Local', cloud: 'OpenAI-compatible',
      baseUrl: 'Base URL', baseUrlHint: 'Localhost, LAN, or an HTTPS cloud endpoint.',
      apiKey: 'API key (stored locally in SQLite)',
      keyHint: 'Leave empty for local Ollama. Requests are sent directly from Rust, never from the WebView.',
      model: 'Model', workspaceTitle: 'Workspace & appearance', browse: 'Browse',
      workspaceHint: 'The agent can read and write only inside this folder; writes require diff approval.',
      theme: 'Theme', auto: 'Auto (system)', dark: 'Dark', light: 'Light',
      language: 'Language', testConnection: 'Test connection', save: 'Save', close: 'Close',
      approvalTitle: 'Approve file change',
      approvalHint: 'Review the unified diff before allowing the agent to write this file.',
      reject: 'Reject', approve: 'Approve & write',
      online: 'Ready', busy: 'Streaming', error: 'Error',
      you: 'You', assistant: 'Assistant', toolResult: 'Tool result', untitled: 'New session',
      copy: 'Copy', copied: 'Copied', deleteSession: 'Delete session',
      noSessions: 'No sessions yet',
      budget: 'Context', compacted: 'History compacted to stay within the 4096-token budget.',
      approvalsPending: 'approval pending', approvalRequired: 'Waiting for your approval.',
      approvalApplied: 'Change applied', approvalRejected: 'Change rejected',
      settingsSaved: 'Settings saved', modelsFound: 'models available',
      connectionFailed: 'Could not reach endpoint', noWorkspace: 'Workspace selection cancelled',
      tauriMissing: 'Tauri runtime unavailable',
      tool_inspect: 'inspect', tool_read: 'read', tool_write: 'write',
      tool_search: 'search', tool_analyze: 'analyze',
      noPending: 'No pending approvals', selectWorkspace: 'Choose a workspace folder'
    },
    ar: {
      settings: 'الإعدادات', newSession: 'جلسة جديدة', history: 'السجل', context: 'السياق',
      workspace: 'مساحة العمل', offlineNote: 'سجل SQLite · أدوات ملفات محصورة بمساحة العمل',
      welcome: 'الوكيل المحلي جاهز',
      welcomeSub: 'أدوات ملفات محصورة بمساحة العمل، ميزانية سياق صارمة 4096 توكن، وموافقتك قبل كل كتابة.',
      chipInspect: 'افحص المشروع', chipAnalyze: 'حلّل الملفات', chipEndpoint: 'نقطة الاتصال المحلية',
      placeholder: 'اكتب طلبك أو اطلب إجراءً على الملفات… (Enter للإرسال، Shift+Enter لسطر جديد)',
      send: 'إرسال', stop: 'إيقاف', budgetNote: 'حد صارم 4096 توكن', pendingApprovals: 'موافقات معلّقة',
      provider: 'مزوّد الخدمة', ollama: 'Ollama / محلي', cloud: 'متوافق مع OpenAI',
      baseUrl: 'عنوان Base URL', baseUrlHint: 'محلي، أو على الشبكة LAN، أو نقطة HTTPS سحابية.',
      apiKey: 'مفتاح API (يُحفظ محلياً في SQLite)',
      keyHint: 'اتركه فارغاً لـ Ollama المحلي. تُرسل الطلبات من Rust مباشرة وليس من الواجهة.',
      model: 'النموذج', workspaceTitle: 'مساحة العمل والمظهر', browse: 'استعراض',
      workspaceHint: 'يمكن للوكيل القراءة والكتابة داخل هذا المجلد فقط، وتتطلب الكتابة الموافقة على الفرق.',
      theme: 'المظهر', auto: 'تلقائي (النظام)', dark: 'داكن', light: 'فاتح',
      language: 'اللغة', testConnection: 'اختبار الاتصال', save: 'حفظ', close: 'إغلاق',
      approvalTitle: 'الموافقة على تعديل ملف',
      approvalHint: 'راجع الفرق الموحّد قبل السماح للوكيل بكتابة هذا الملف.',
      reject: 'رفض', approve: 'موافقة وكتابة',
      online: 'جاهز', busy: 'جارٍ التدفق', error: 'خطأ',
      you: 'أنت', assistant: 'المساعد', toolResult: 'نتيجة أداة', untitled: 'جلسة جديدة',
      copy: 'نسخ', copied: 'تم النسخ', deleteSession: 'حذف الجلسة',
      noSessions: 'لا توجد جلسات بعد',
      budget: 'السياق', compacted: 'تم ضغط السجل للبقاء ضمن ميزانية 4096 توكن.',
      approvalsPending: 'موافقة معلّقة', approvalRequired: 'بانتظار موافقتك.',
      approvalApplied: 'تم تطبيق التعديل', approvalRejected: 'تم رفض التعديل',
      settingsSaved: 'تم حفظ الإعدادات', modelsFound: 'نموذج متاح',
      connectionFailed: 'تعذّر الوصول إلى نقطة الاتصال', noWorkspace: 'تم إلغاء اختيار مساحة العمل',
      tauriMissing: 'بيئة Tauri غير متاحة',
      tool_inspect: 'فحص', tool_read: 'قراءة', tool_write: 'كتابة',
      tool_search: 'بحث', tool_analyze: 'تحليل',
      noPending: 'لا توجد موافقات معلّقة', selectWorkspace: 'اختر مجلد مساحة العمل'
    }
  };

  const $ = (id) => document.getElementById(id);
  const el = {
    sessionList: $('sessionList'), newSessionBtn: $('newSessionBtn'),
    headerTitle: $('headerTitle'), statusDot: $('statusDot'), statusText: $('statusText'),
    budgetPill: $('budgetPill'), sideBudgetText: $('sideBudgetText'), sideMeter: $('sideMeter'),
    workspacePath: $('workspacePath'), langBtn: $('langBtn'), themeBtn: $('themeBtn'),
    settingsBtn: $('settingsBtn'), chatScroll: $('chatScroll'), chatInner: $('chatInner'),
    emptyState: $('emptyState'), promptInput: $('promptInput'), modelSelect: $('modelSelect'),
    refreshModelsBtn: $('refreshModelsBtn'), sendBtn: $('sendBtn'), sendIcon: $('sendIcon'),
    sendLabel: $('sendLabel'), endpointLabel: $('endpointLabel'), pendingLink: $('pendingLink'),
    settingsDialog: $('settingsDialog'), settingsCloseBtn: $('settingsCloseBtn'),
    settingsSaveBtn: $('settingsSaveBtn'), settingsTestBtn: $('settingsTestBtn'),
    baseUrlInput: $('baseUrlInput'), apiKeyInput: $('apiKeyInput'), apiKeyField: $('apiKeyField'),
    keyToggleBtn: $('keyToggleBtn'), keyToggleIcon: $('keyToggleIcon'), modelInput: $('modelInput'),
    modelListDesktop: $('modelListDesktop'), workspaceInput: $('workspaceInput'),
    pickWorkspaceBtn: $('pickWorkspaceBtn'), themeSelect: $('themeSelect'), langSelect: $('langSelect'),
    refreshModelsSettingsBtn: $('refreshModelsSettingsBtn'),
    approvalDialog: $('approvalDialog'), approvalCloseBtn: $('approvalCloseBtn'),
    approvalPath: $('approvalPath'), approvalRisk: $('approvalRisk'), approvalDiff: $('approvalDiff'),
    approvalApproveBtn: $('approvalApproveBtn'), approvalRejectBtn: $('approvalRejectBtn'),
    toast: $('toast')
  };

  const state = {
    sessions: [], activeId: null, messages: [], pendingActions: [],
    endpoint: { kind: 'ollama', base_url: 'http://127.0.0.1:11434', api_key: '', model: 'qwen2.5-coder:3b', temperature: 0.2, max_output_tokens: 1024 },
    workspace: '', language: 'english', theme: 'auto', totalBudget: 4096, outputReserve: 1024,
    tokenUsage: 0, streaming: false, streamSessionId: null, deltaBuffer: '',
    liveBubble: null, liveFrame: null, currentApproval: null, models: [], toastTimer: null
  };

  let codeBlocks = [];

  function t(key) {
    return I18N[state.language === 'arabic' ? 'ar' : 'en'][key] ?? I18N.en[key] ?? key;
  }
  function icon(id, cls = 'icon') {
    return '<svg class="' + cls + '" aria-hidden="true"><use href="#' + id + '"/></svg>';
  }
  function escapeHtml(s) {
    return String(s ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }
  function notify(msg) {
    el.toast.textContent = msg;
    el.toast.classList.add('show');
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => el.toast.classList.remove('show'), 2800);
  }
  function setStatus(kind) {
    el.statusDot.className = 'status-dot' + (kind === 'busy' ? ' busy' : kind === 'ok' ? ' online' : '');
    el.statusText.textContent = kind === 'busy' ? t('busy') : kind === 'error' ? t('error') : t('online');
  }
  function call(cmd, args = {}) {
    if (!invoke) { notify(t('tauriMissing')); return Promise.reject(new Error('Tauri runtime unavailable')); }
    return invoke(cmd, args);
  }
  function activeSession() {
    return state.sessions.find(s => s.id === state.activeId) || null;
  }
  function currentLangCode() {
    return state.language === 'arabic' ? 'ar' : 'en';
  }

  /* ---------- Localization, theme, direction ---------- */
  function applyLocale() {
    const lang = currentLangCode();
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    document.title = 'Aster Agent';
    document.querySelectorAll('[data-i18n]').forEach(node => { node.textContent = t(node.dataset.i18n); });
    document.querySelectorAll('[data-i18n-placeholder]').forEach(node => { node.placeholder = t(node.dataset.i18nPlaceholder); });
    el.langBtn.title = t('language') + ': ' + (lang === 'ar' ? 'العربية' : 'English');
    el.themeBtn.title = t('theme');
    el.settingsBtn.title = t('settings');
    el.refreshModelsBtn.title = t('model');
    el.pickWorkspaceBtn.title = t('browse');
    renderSessions();
    renderMessages();
    updateBudget();
    updatePendingLink();
    updateEndpointLabel();
  }
  function applyTheme() {
    if (state.theme === 'auto') document.documentElement.removeAttribute('data-theme');
    else document.documentElement.setAttribute('data-theme', state.theme);
  }

  /* ---------- Markdown & rendering ---------- */
  function renderMarkdown(src) {
    codeBlocks = [];
    const escaped = escapeHtml(src);
    const fence = /```([\w+#.-]*)\n?([\s\S]*?)```/g;
    const parts = [];
    let last = 0;
    let match;
    while ((match = fence.exec(escaped)) !== null) {
      parts.push({ type: 'text', value: escaped.slice(last, match.index) });
      parts.push({ type: 'code', lang: match[1] || 'text', value: match[2].replace(/\n$/, '') });
      last = fence.lastIndex;
    }
    parts.push({ type: 'text', value: escaped.slice(last) });
    const inline = (text) => text.replace(/`([^`\n]+)`/g, '<code>$1</code>');
    return parts.map(part => {
      if (part.type === 'code') {
        const idx = codeBlocks.push(part.value) - 1;
        const langLabel = part.lang.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>');
        return '<div class="code-block" dir="ltr"><div class="code-head"><span>' + escapeHtml(langLabel) +
          '</span><button type="button" class="copy" data-copy="' + idx + '">' + icon('i-copy', 'icon-sm') +
          '<span>' + t('copy') + '</span></button></div><pre><code>' + part.value + '</code></pre></div>';
      }
      return part.value.split(/\n{2,}/).map(p => p.trim() ? '<p>' + inline(p).replace(/\n/g, '<br>') + '</p>' : '').join('');
    }).join('');
  }
  function messageNode(msg, streamingNow = false) {
    const role = typeof msg.role === 'string' ? msg.role : (msg.role?.toLowerCase?.() || 'assistant');
    const wrap = document.createElement('div');
    wrap.className = 'msg ' + (role === 'user' ? 'user' : 'assistant');
    const head = document.createElement('div');
    head.className = 'msg-head';
    const label = role === 'user' ? t('you') : role === 'tool' ? t('toolResult') : (state.endpoint.model || t('assistant'));
    head.innerHTML = '<span class="avatar">' + icon(role === 'user' ? 'i-user' : role === 'tool' ? 'i-code' : 'i-spark', 'icon-sm') +
      '</span><span>' + escapeHtml(label) + '</span>' + (role === 'tool' && msg.tool_json ? '<span class="tool-tag">' + escapeHtml(String(msg.tool_json)) + '</span>' : '');
    const bubble = document.createElement('div');
    bubble.className = 'bubble';
    bubble.setAttribute('dir', 'auto');
    if (streamingNow && !msg.content) {
      bubble.innerHTML = '<div class="typing"><i></i><i></i><i></i></div>';
    } else {
      bubble.innerHTML = renderMarkdown(msg.content) + (streamingNow ? '<span class="cursor"></span>' : '');
    }
    wrap.appendChild(head);
    wrap.appendChild(bubble);
    return wrap;
  }
  function renderMessages() {
    el.chatInner.querySelectorAll('.msg').forEach(n => n.remove());
    if (!state.messages.length && !state.streaming) {
      el.emptyState.hidden = false;
      return;
    }
    el.emptyState.hidden = true;
    for (const m of state.messages) {
      el.chatInner.appendChild(messageNode(m, false));
    }
    if (state.streaming && state.liveBubble) {
      const wrap = document.createElement('div');
      wrap.className = 'msg assistant';
      wrap.innerHTML = '<div class="msg-head"><span class="avatar">' + icon('i-spark', 'icon-sm') +
        '</span><span>' + escapeHtml(state.endpoint.model || t('assistant')) + '</span></div>';
      wrap.appendChild(state.liveBubble);
      el.chatInner.appendChild(wrap);
    }
    scrollToBottom();
  }
  function scrollToBottom() {
    el.chatScroll.scrollTop = el.chatScroll.scrollHeight;
  }
  function renderSessions() {
    el.sessionList.innerHTML = '';
    const sorted = [...state.sessions].sort((a, b) => String(b.updated_at || '').localeCompare(String(a.updated_at || '')));
    if (!sorted.length) {
      el.sessionList.innerHTML = '<span class="hint" style="padding:4px 8px">' + escapeHtml(t('noSessions')) + '</span>';
    }
    for (const s of sorted) {
      const row = document.createElement('div');
      row.className = 'session-item' + (s.id === state.activeId ? ' active' : '');
      row.setAttribute('role', 'listitem');
      row.innerHTML = icon('i-chat', 'icon-sm') +
        '<span class="session-title">' + escapeHtml(s.title || t('untitled')) + '</span>';
      const del = document.createElement('button');
      del.className = 'session-delete';
      del.title = t('deleteSession');
      del.setAttribute('aria-label', t('deleteSession'));
      del.innerHTML = icon('i-trash', 'icon-sm');
      del.addEventListener('click', async (e) => {
        e.stopPropagation();
        if (state.streaming) return;
        try {
          await call('delete_session', { sessionId: s.id });
          state.sessions = state.sessions.filter(x => x.id !== s.id);
          if (!state.sessions.length) await createSession();
          else if (state.activeId === s.id) await selectSession(state.sessions[0].id);
          else renderSessions();
        } catch (err) { notify(String(err)); }
      });
      row.appendChild(del);
      row.addEventListener('click', () => { if (!state.streaming) selectSession(s.id).catch(e => notify(String(e))); });
      el.sessionList.appendChild(row);
    }
    const active = activeSession();
    el.headerTitle.textContent = active ? (active.title || t('untitled')) : 'Aster Agent';
  }
  function updateBudget() {
    const used = state.tokenUsage;
    const pct = Math.min(100, Math.round((used / state.totalBudget) * 100));
    el.budgetPill.textContent = used + ' / ' + state.totalBudget;
    el.sideBudgetText.textContent = used + ' / ' + state.totalBudget;
    el.sideMeter.firstElementChild.style.width = pct + '%';
    el.sideMeter.className = 'meter' + (used > state.totalBudget ? ' over' : used > state.totalBudget * 0.8 ? ' warn' : '');
    el.workspacePath.textContent = state.workspace || '—';
    el.workspacePath.title = state.workspace || '';
  }
  function updateEndpointLabel() {
    el.endpointLabel.textContent = (state.endpoint.kind === 'ollama' ? 'Ollama' : 'OpenAI-compatible') +
      ' · ' + (state.endpoint.base_url || '—') + ' · ' + (state.endpoint.model || '—');
    el.modelSelect.innerHTML = '';
    const models = state.models.length ? state.models : (state.endpoint.model ? [state.endpoint.model] : []);
    for (const m of models) {
      const opt = document.createElement('option');
      opt.value = m;
      opt.textContent = m;
      if (m === state.endpoint.model) opt.selected = true;
      el.modelSelect.appendChild(opt);
    }
    if (!models.length) {
      const opt = document.createElement('option');
      opt.value = state.endpoint.model;
      opt.textContent = state.endpoint.model || '—';
      el.modelSelect.appendChild(opt);
    }
    el.modelListDesktop.innerHTML = models.map(m => '<option value="' + escapeHtml(m) + '"></option>').join('');
    el.baseUrlInput.value = state.endpoint.base_url;
    el.apiKeyInput.value = state.endpoint.api_key;
    el.apiKeyField.hidden = state.endpoint.kind === 'ollama';
    el.workspaceInput.value = state.workspace;
    el.themeSelect.value = state.theme;
    el.langSelect.value = currentLangCode();
    document.querySelectorAll('[data-provider]').forEach(b => {
      b.setAttribute('aria-pressed', String(
        (b.dataset.provider === 'ollama' && state.endpoint.kind === 'ollama') ||
        (b.dataset.provider === 'openai' && state.endpoint.kind === 'openai_compatible')
      ));
    });
    el.apiKeyInput.type = 'password';
    el.keyToggleIcon.innerHTML = '<use href="#i-eye"/>';
  }
  function updatePendingLink() {
    const n = state.pendingActions.length;
    el.pendingLink.textContent = (n ? n + ' ' + t('approvalsPending') : t('pendingApprovals'));
    el.pendingLink.hidden = n === 0;
  }

  /* ---------- Session & command helpers ---------- */
  async function refreshSessions() {
    state.sessions = await call('list_sessions');
    renderSessions();
  }
  async function selectSession(sessionId) {
    state.activeId = sessionId;
    state.messages = await call('load_messages', { sessionId });
    state.tokenUsage = await call('token_usage', { sessionId });
    const session = activeSession();
    if (session) {
      state.endpoint.model = session.model || state.endpoint.model;
    }
    renderSessions(); renderMessages(); updateBudget(); updateEndpointLabel(); updatePendingLink();
  }
  async function createSession() {
    const session = await call('create_session');
    state.sessions = await call('list_sessions');
    await selectSession(session.id);
  }
  async function refreshModels() {
    try {
      const models = await call('list_models');
      state.models = models || [];
      updateEndpointLabel();
      if (state.models.length) notify(state.models.length + ' ' + t('modelsFound'));
      else setStatus('error');
    } catch (err) {
      setStatus('error');
      notify(t('connectionFailed') + ': ' + String(err).slice(0, 160));
    }
  }
  async function saveEndpoint() {
    const next = {
      ...state.endpoint,
      kind: state.endpoint.kind === 'openai_compatible' ? 'openai_compatible' : 'ollama',
      base_url: el.baseUrlInput.value.trim().replace(/\/+$/, ''),
      api_key: el.apiKeyInput.value,
      model: el.modelInput.value.trim()
    };
    await call('set_endpoint', { endpoint: next });
    state.endpoint = next;
    state.models = [];
    renderMessages();
    updateEndpointLabel();
    notify(t('settingsSaved'));
    refreshModels().catch(() => {});
  }

  /* ---------- Streaming ---------- */
  function beginStream(sessionId) {
    state.streaming = true;
    state.streamSessionId = sessionId;
    state.deltaBuffer = '';
    state.liveBubble = document.createElement('div');
    state.liveBubble.className = 'bubble';
    state.liveBubble.setAttribute('dir', 'auto');
    state.liveBubble.innerHTML = '<div class="typing"><i></i><i></i><i></i></div>';
    el.emptyState.hidden = true;
    el.sendLabel.textContent = t('stop');
    el.sendIcon.innerHTML = '<use href="#i-stop"/>';
    setStatus('busy');
    renderMessages();
  }
  function paintStream() {
    state.liveFrame = null;
    if (!state.liveBubble) return;
    state.liveBubble.innerHTML = renderMarkdown(state.deltaBuffer) + '<span class="cursor"></span>';
    scrollToBottom();
  }
  function onDelta(payload) {
    if (!state.streaming || payload.session_id !== state.streamSessionId) return;
    state.deltaBuffer += payload.delta || '';
    if (!state.liveFrame) state.liveFrame = requestAnimationFrame(paintStream);
  }
  function endStream() {
    state.streaming = false;
    state.streamSessionId = null;
    state.liveBubble = null;
    if (state.liveFrame) cancelAnimationFrame(state.liveFrame);
    state.liveFrame = null;
    el.sendLabel.textContent = t('send');
    el.sendIcon.innerHTML = '<use href="#i-send"/>';
    setStatus('ok');
  }
  async function runTurn(sessionId, command, args = {}) {
    beginStream(sessionId);
    try {
      const turn = await call(command, { sessionId, ...args });
      if (turn.budget) {
        state.tokenUsage = turn.budget.after_tokens ?? state.tokenUsage;
        if (turn.compacted) notify(t('compacted'));
      }
      state.pendingActions = await call('pending_actions');
      await selectSession(sessionId);
      if (turn.tool_log && turn.tool_log.length) {
        // Tool outcomes are already persisted by Rust and shown in the transcript.
      }
      return turn;
    } catch (err) {
      await selectSession(sessionId).catch(() => {});
      notify(String(err).slice(0, 260));
      setStatus('error');
      return null;
    } finally {
      endStream();
      renderMessages();
      updateBudget();
      updatePendingLink();
    }
  }
  async function sendMessage() {
    if (state.streaming) return;
    const text = el.promptInput.value.trim();
    if (!text) return;
    if (!state.activeId) await createSession();
    const sessionId = state.activeId;
    el.promptInput.value = '';
    autoResize();
    const turn = await runTurn(sessionId, 'chat_send', { text });
    if (turn?.pending_actions?.length) openNextApproval();
  }

  /* ---------- Diff approval ---------- */
  function formatDiff(diff) {
    return String(diff || '').split('\n').map(line => {
      const cls = line.startsWith('+') && !line.startsWith('+++') ? 'diff-add'
        : line.startsWith('-') && !line.startsWith('---') ? 'diff-del'
        : line.startsWith('@@') ? 'diff-hunk' : 'diff-meta';
      return '<span class="' + cls + '">' + escapeHtml(line) + '</span>';
    }).join('\n');
  }
  function openNextApproval() {
    const action = state.pendingActions[0];
    if (!action) { notify(t('noPending')); return; }
    state.currentApproval = action;
    el.approvalPath.textContent = action.path;
    el.approvalRisk.textContent = String(action.risk || 'low');
    el.approvalRisk.className = 'risk ' + String(action.risk || 'low');
    el.approvalDiff.innerHTML = formatDiff(action.diff);
    if (!el.approvalDialog.open) el.approvalDialog.showModal();
  }
  async function decideApproval(approved) {
    const action = state.currentApproval;
    if (!action) return;
    state.currentApproval = null;
    el.approvalDialog.close();
    try {
      const result = await call('decide_action', {
        actionId: action.id, sessionId: action.session_id, approved: Boolean(approved)
      });
      state.pendingActions = await call('pending_actions');
      notify(result.message || (approved ? t('approvalApplied') : t('approvalRejected')));
      await selectSession(action.session_id);
      if (approved) {
        await runTurn(action.session_id, 'chat_resume');
      }
      if (state.pendingActions.length) openNextApproval();
    } catch (err) { notify(String(err).slice(0, 260)); }
  }

  /* ---------- Events ---------- */
  function autoResize() {
    el.promptInput.style.height = 'auto';
    el.promptInput.style.height = Math.min(el.promptInput.scrollHeight, 180) + 'px';
  }
  function bindEvents() {
    el.sendBtn.addEventListener('click', sendMessage);
    el.promptInput.addEventListener('input', autoResize);
    el.promptInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); sendMessage(); }
    });
    el.newSessionBtn.addEventListener('click', () => { if (!state.streaming) createSession().catch(e => notify(String(e))); });
    el.refreshModelsBtn.addEventListener('click', refreshModels);
    el.refreshModelsSettingsBtn.addEventListener('click', refreshModels);
    el.langBtn.addEventListener('click', async () => {
      const next = state.language === 'arabic' ? 'en' : 'ar';
      try {
        await call('set_language', { language: next });
        state.language = next === 'ar' ? 'arabic' : 'english';
        applyLocale();
      } catch (err) { notify(String(err)); }
    });
    el.themeBtn.addEventListener('click', () => {
      const order = ['auto', 'dark', 'light'];
      state.theme = order[(order.indexOf(state.theme) + 1) % order.length];
      localStorage.setItem('aster.desktop.theme', state.theme);
      applyTheme();
    });
    el.settingsBtn.addEventListener('click', () => el.settingsDialog.showModal());
    el.settingsCloseBtn.addEventListener('click', () => el.settingsDialog.close());
    el.pendingLink.addEventListener('click', openNextApproval);
    el.chatInner.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-copy]');
      if (!btn) return;
      const code = codeBlocks[Number(btn.dataset.copy)] || '';
      if (navigator.clipboard?.writeText) navigator.clipboard.writeText(code).catch(() => {});
      btn.classList.add('copied');
      btn.innerHTML = icon('i-check', 'icon-sm') + '<span>' + t('copied') + '</span>';
      setTimeout(() => {
        btn.classList.remove('copied');
        btn.innerHTML = icon('i-copy', 'icon-sm') + '<span>' + t('copy') + '</span>';
      }, 1500);
    });
    el.chatInner.addEventListener('click', (e) => {
      const chip = e.target.closest('[data-prompt]');
      if (!chip) return;
      const ar = currentLangCode() === 'ar';
      const prompts = {
        inspect: ar ? 'افحص ملفات مساحة العمل واذكر بنية المشروع.' : 'Inspect the workspace and summarize the project structure.',
        analyze: ar ? 'حلّل الملفات في مساحة العمل واقترح تحسينات.' : 'Analyze files in the workspace and suggest improvements.',
        settings: ''
      };
      if (chip.dataset.prompt === 'settings') { el.settingsDialog.showModal(); return; }
      el.promptInput.value = prompts[chip.dataset.prompt];
      autoResize();
      el.promptInput.focus();
    });
    document.querySelectorAll('[data-provider]').forEach(btn => {
      btn.addEventListener('click', () => {
        const kind = btn.dataset.provider === 'ollama' ? 'ollama' : 'openai_compatible';
        state.endpoint.kind = kind;
        state.endpoint.base_url = kind === 'ollama' ? 'http://127.0.0.1:11434' : 'https://api.openai.com/v1';
        state.models = [];
        updateEndpointLabel();
      });
    });
    el.keyToggleBtn.addEventListener('click', () => {
      const show = el.apiKeyInput.type === 'password';
      el.apiKeyInput.type = show ? 'text' : 'password';
      el.keyToggleIcon.innerHTML = '<use href="#' + (show ? 'i-eye-off' : 'i-eye') + '"/>';
    });
    el.modelSelect.addEventListener('change', async () => {
      state.endpoint.model = el.modelSelect.value;
      updateEndpointLabel();
      try { await call('set_endpoint', { endpoint: state.endpoint }); } catch (err) { notify(String(err)); }
    });
    el.modelInput.addEventListener('change', () => { state.endpoint.model = el.modelInput.value.trim(); });
    el.settingsSaveBtn.addEventListener('click', async () => {
      try {
        await saveEndpoint();
        el.settingsDialog.close();
      } catch (err) { notify(String(err).slice(0, 240)); }
    });
    el.settingsTestBtn.addEventListener('click', refreshModels);
    el.pickWorkspaceBtn.addEventListener('click', async () => {
      try {
        const chosen = await call('choose_workspace');
        if (!chosen) { notify(t('noWorkspace')); return; }
        const applied = await call('set_workspace', { path: chosen });
        state.workspace = applied;
        updateBudget(); updateEndpointLabel();
        notify(t('settingsSaved'));
      } catch (err) { notify(String(err).slice(0, 240)); }
    });
    el.themeSelect.addEventListener('change', () => {
      state.theme = el.themeSelect.value;
      localStorage.setItem('aster.desktop.theme', state.theme);
      applyTheme();
    });
    el.langSelect.addEventListener('change', async () => {
      const next = el.langSelect.value;
      try {
        await call('set_language', { language: next });
        state.language = next === 'ar' ? 'arabic' : 'english';
        applyLocale();
      } catch (err) { notify(String(err)); }
    });
    el.approvalApproveBtn.addEventListener('click', () => decideApproval(true));
    el.approvalRejectBtn.addEventListener('click', () => decideApproval(false));
    el.approvalCloseBtn.addEventListener('click', () => {
      el.approvalDialog.close();
      state.currentApproval = null;
    });
  }

  /* ---------- Boot ---------- */
  async function boot() {
    state.theme = localStorage.getItem('aster.desktop.theme') || 'auto';
    applyTheme();
    bindEvents();
    if (!listen) { notify(t('tauriMissing')); setStatus('error'); return; }
    await listen('chat-delta', (event) => onDelta(event.payload));
    try {
      const data = await call('bootstrap');
      state.language = data.language;
      state.endpoint = data.endpoint;
      state.workspace = data.workspace;
      state.totalBudget = data.total_budget || 4096;
      state.outputReserve = data.output_reserve || 1024;
      state.sessions = data.sessions || [];
      state.pendingActions = data.pending_actions || [];
      applyLocale();
      if (state.sessions.length) {
        await selectSession(state.sessions[0].id);
      } else {
        await createSession();
      }
      setStatus('ok');
      refreshModels().catch(() => {});
      if (state.pendingActions.length) openNextApproval();
    } catch (err) {
      notify(String(err));
      setStatus('error');
    }
  }
  boot();
})();
