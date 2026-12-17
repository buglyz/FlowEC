// FlowEC GitHub Pages — Interactive Showcase, Fan Curve Sandbox, Lightbox & Release Sync
(function () {
  'use strict';

  // 1. Scroll-triggered Editorial Reveal
  const revealEls = document.querySelectorAll('.reveal');
  if ('IntersectionObserver' in window) {
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.12, rootMargin: '0px 0px -32px 0px' }
    );
    revealEls.forEach((el) => io.observe(el));
  } else {
    revealEls.forEach((el) => el.classList.add('is-visible'));
  }

  // 2. Real Repository Screenshot Showcase Switcher
  const SHOWCASE_DATA = {
    options: {
      img: './images/options-fan-control.png',
      alt: 'FlowEC 原生选项设置与风扇控制仪表盘',
      isTaskbar: false,
      eyebrow: 'OPTIONS DIALOG · ZERO SCROLL',
      title: '原生「选项设置 → 风扇控制」仪表盘',
      desc: '精简为 3 栏暖亚麻侧边导航（风扇控制 / 任务栏设置 / 常规设置），首屏零滚动即可完成实时状态监测、模式切换、5 点曲线编辑与 1 分钟–8 小时四曲线趋势追踪。',
      bullets: [
        '顶部 PawnIO 硬件就绪状态胶囊与原厂释放（0xFF）快速开关',
        '4 格实时 KPI 卡片：CPU 温度、GPU 温度、当前占空比、双风扇 RPM',
        '3 段式模式分段控制器：自动阶梯曲线 / 目标温度闭环 / 手动固定转速',
        'DirectWrite 抗锯齿画布直接拖拽 5 点曲线节点，无需外部 GUI 框架'
      ]
    },
    menu: {
      img: './images/context-menu.png',
      alt: 'FlowEC Warm Paper & Terracotta 级联右键菜单',
      isTaskbar: false,
      eyebrow: 'CASCADING CONTEXT MENU',
      title: '暖纸赤陶级联右键菜单',
      desc: '自绘 32-bit 抗锯齿圆角阴影浮层菜单，任务栏控制栏与系统托盘共用一套精简交互，悬停展开与键盘导航兼备。',
      bullets: [
        '悬停「风扇控制」子菜单实时显示当前占空比与 Fan1 / Fan2 双风扇转速',
        '一键切换静音 / 平衡 / 性能 / 自定义预设或目标温控（70°C）闭环模式',
        '支持 20%–100% 手动固定转速、一键释放交还原厂固件（0xFF）',
        '底部直达「风扇控制设置...」选项页，减少多余点击路径'
      ]
    },
    taskbar: {
      img: './images/taskbar-bar.png',
      alt: 'FlowEC Windows 任务栏实时控制栏',
      isTaskbar: true,
      eyebrow: 'TASKBAR LIVE TELEMETRY',
      title: '任务栏实时控制栏',
      desc: '轻盈嵌入 Windows 任务栏，内置含「风扇占空比」与「风扇转速 (RPM)」在内的 15 项核心监控指标，抬眼即可掌握系统脉搏。',
      bullets: [
        '同步呈现上传/下载网速、CPU/内存占用、CPU/GPU 温度与风扇占空比',
        '支持状态条与历史曲线叠层显示，高 DPI 清晰锐利',
        '悬停 Tooltip 即时展示当前温控模式与双风扇实测转速',
        '支持配置双击任务栏监控条直达「风扇控制」仪表盘'
      ]
    }
  };

  const tabBtns = document.querySelectorAll('.gallery-tab');
  const galImg = document.getElementById('gallery-img');
  const galMedia = document.getElementById('gallery-media');
  const galEyebrow = document.getElementById('gallery-eyebrow');
  const galTitle = document.getElementById('gallery-title');
  const galDesc = document.getElementById('gallery-desc');
  const galList = document.getElementById('gallery-list');

  function setShowcaseTab(key) {
    const item = SHOWCASE_DATA[key];
    if (!item) return;
    tabBtns.forEach((b) => {
      const active = b.dataset.tab === key;
      b.classList.toggle('is-active', active);
      b.setAttribute('aria-selected', String(active));
    });
    galImg.src = item.img;
    galImg.alt = item.alt;
    galImg.classList.toggle('is-taskbar', item.isTaskbar);
    galMedia.dataset.lightbox = item.img;
    galEyebrow.textContent = item.eyebrow;
    galTitle.textContent = item.title;
    galDesc.textContent = item.desc;
    galList.innerHTML = item.bullets.map((text) => `<li>${text}</li>`).join('');
  }

  tabBtns.forEach((btn) => btn.addEventListener('click', () => setShowcaseTab(btn.dataset.tab)));
  setShowcaseTab('options');

  // 3. Interactive 5-Point Fan Curve Sandbox
  const CURVE_PRESETS = {
    quiet: [
      { t: 45, d: 15 },
      { t: 58, d: 30 },
      { t: 70, d: 48 },
      { t: 82, d: 75 },
      { t: 90, d: 100 }
    ],
    balanced: [
      { t: 43, d: 40 },
      { t: 57, d: 54 },
      { t: 67, d: 75 },
      { t: 78, d: 87 },
      { t: 90, d: 100 }
    ],
    performance: [
      { t: 40, d: 45 },
      { t: 52, d: 64 },
      { t: 64, d: 82 },
      { t: 74, d: 92 },
      { t: 84, d: 100 }
    ]
  };

  let activePreset = 'balanced';
  const curveSvg = document.getElementById('curve-svg');
  const slider = document.getElementById('sim-temp-slider');
  const tempOut = document.getElementById('sim-temp-val');
  const dutyOut = document.getElementById('sim-duty-val');
  const presetBtns = document.querySelectorAll('.preset-btn');

  function evalDuty(pts, temp) {
    if (temp <= pts[0].t) return pts[0].d;
    const last = pts[pts.length - 1];
    if (temp >= last.t) return last.d;
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i];
      const b = pts[i + 1];
      if (temp >= a.t && temp <= b.t) {
        const u = (temp - a.t) / (b.t - a.t);
        return a.d + (b.d - a.d) * u;
      }
    }
    return last.d;
  }

  function renderCurveSandbox() {
    const pts = CURVE_PRESETS[activePreset];
    const temp = Number(slider.value);
    const duty = Math.round(evalDuty(pts, temp));
    tempOut.textContent = `${temp} °C`;
    dutyOut.textContent = `${duty} %`;

    const x0 = 46, y0 = 18, w = 530, h = 186;
    const mx = (t) => x0 + ((t - 30) / 70) * w;
    const my = (d) => y0 + h - (d / 100) * h;

    const hGrid = [0, 25, 50, 75, 100]
      .map((v) => {
        const y = my(v);
        return `<line x1="${x0}" y1="${y}" x2="${x0 + w}" y2="${y}" stroke="#ECE7DC" stroke-width="1"/>
                <text x="${x0 - 8}" y="${y + 4}" text-anchor="end" fill="#8B857B" font-size="11" font-family="Cascadia Code, monospace">${v}%</text>`;
      })
      .join('');
    const vGrid = [30, 40, 50, 60, 70, 80, 90, 100]
      .map((t) => {
        const x = mx(t);
        return `<line x1="${x}" y1="${y0}" x2="${x}" y2="${y0 + h}" stroke="#F2EEE5" stroke-width="1"/>
                <text x="${x}" y="${y0 + h + 18}" text-anchor="middle" fill="#8B857B" font-size="11" font-family="Cascadia Code, monospace">${t}°</text>`;
      })
      .join('');

    const fullPts = [{ t: 30, d: pts[0].d }, ...pts, { t: 100, d: pts[pts.length - 1].d }];
    const lineD = fullPts.map((p, i) => `${i === 0 ? 'M' : 'L'}${mx(p.t).toFixed(1)},${my(p.d).toFixed(1)}`).join(' ');
    const areaD = `${lineD} L${mx(100).toFixed(1)},${(y0 + h).toFixed(1)} L${mx(30).toFixed(1)},${(y0 + h).toFixed(1)} Z`;

    const curX = mx(temp).toFixed(1);
    const curY = my(duty).toFixed(1);

    const nodes = pts
      .map(
        (p) =>
          `<circle cx="${mx(p.t).toFixed(1)}" cy="${my(p.d).toFixed(1)}" r="5" fill="#FAF8F4" stroke="#BD5C3C" stroke-width="2.4"/>`
      )
      .join('');

    curveSvg.innerHTML = `
      <defs>
        <linearGradient id="pgCurveFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#D97757" stop-opacity="0.22"/>
          <stop offset="100%" stop-color="#D97757" stop-opacity="0.02"/>
        </linearGradient>
      </defs>
      ${hGrid}
      ${vGrid}
      <path d="${areaD}" fill="url(#pgCurveFill)"/>
      <path d="${lineD}" fill="none" stroke="#BD5C3C" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>
      ${nodes}
      <line x1="${curX}" y1="${y0}" x2="${curX}" y2="${y0 + h}" stroke="#B8873D" stroke-width="1.5" stroke-dasharray="5 4"/>
      <circle cx="${curX}" cy="${curY}" r="7" fill="#D97757" stroke="#FFFFFF" stroke-width="2.5"/>
      <rect x="${Math.min(x0 + w - 74, Math.max(x0 + 4, Number(curX) - 34))}" y="${y0 + 4}" width="68" height="22" rx="6" fill="#F6E6C9"/>
      <text x="${Math.min(x0 + w - 40, Math.max(x0 + 38, Number(curX)))}" y="${y0 + 19}" text-anchor="middle" fill="#8A5E1B" font-size="11.5" font-weight="600" font-family="Cascadia Code, monospace">${temp}°C · ${duty}%</text>
    `;
  }

  presetBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      activePreset = btn.dataset.preset;
      presetBtns.forEach((b) => b.classList.toggle('is-active', b === btn));
      renderCurveSandbox();
    });
  });
  slider.addEventListener('input', renderCurveSandbox);
  renderCurveSandbox();

  // 4. Copy winget Command
  const copyBtn = document.getElementById('copy-pawnio');
  const cmdText = document.getElementById('pawnio-cmd').textContent.trim();
  copyBtn.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(cmdText);
      copyBtn.textContent = '已复制';
      setTimeout(() => { copyBtn.textContent = '复制'; }, 1800);
    } catch {
      copyBtn.textContent = '请手动复制';
    }
  });

  // 5. Image Lightbox
  const lightbox = document.getElementById('lightbox');
  const lightboxImg = document.getElementById('lightbox-img');
  const lightboxClose = document.getElementById('lightbox-close');

  function openLightbox(src) {
    if (!src) return;
    lightboxImg.src = src;
    lightbox.classList.add('is-open');
  }
  function closeLightbox() {
    lightbox.classList.remove('is-open');
  }

  document.addEventListener('click', (ev) => {
    const trigger = ev.target.closest('[data-lightbox]');
    if (trigger) {
      openLightbox(trigger.dataset.lightbox);
    }
  });
  lightboxClose.addEventListener('click', closeLightbox);
  lightbox.addEventListener('click', (ev) => {
    if (ev.target === lightbox) closeLightbox();
  });
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') closeLightbox();
  });

  // 6. Live GitHub Release Version & Direct Installer Link (Graceful Fallback)
  fetch('https://api.github.com/repos/buglyz/FlowEC/releases/latest')
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      if (!rel || !rel.tag_name) return;
      const verEl = document.getElementById('nav-version');
      if (verEl) verEl.textContent = rel.tag_name;
      const setupAsset = (rel.assets || []).find((a) => /Setup-x64\.exe$/i.test(a.name));
      const dlUrl = setupAsset ? setupAsset.browser_download_url : rel.html_url;
      if (dlUrl) {
        ['nav-download-btn', 'hero-download-btn', 'step-download-btn'].forEach((id) => {
          const el = document.getElementById(id);
          if (el) el.href = dlUrl;
        });
      }
    })
    .catch(() => {});
})();
