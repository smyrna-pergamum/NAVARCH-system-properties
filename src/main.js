import { invoke } from '@tauri-apps/api/core';
import './style.css';

const modules = [
  ['⌂', 'Sistem Özeti', 'Genel durum ve temel bilgiler'],
  ['▣', 'Donanım', 'Sistem bileşenleri ve envanter'],
  ['▤', 'Yazılım', 'Kurulu uygulamalar ve lisanslar'],
  ['▧', 'Aygıt Yöneticisi', 'Aygıtlar, sürücüler ve durum'],
  ['♢', 'Sistem Koruması', 'Güvenlik ve bütünlük'],
  ['⌁', 'Performans', 'Kaynak kullanımı ve grafikler'],
  ['⚙', 'Gelişmiş Ayarlar', 'Sistem, kullanıcı ve ortam'],
  ['↻', 'Başlangıç ve Kurtarma', 'Önyükleme ve kurtarma'],
  ['◎', 'Ağ', 'Bağlantılar, IP ve trafik'],
  ['▦', 'Araçlar', 'Yönetim ve sistem araçları'],
];
const toolNames = ['Olay Görüntüleyici', 'Hizmetler', 'Kayıt Defteri', 'Görev Zamanlayıcı', 'Aygıt Yöneticisi', 'Disk Yönetimi', 'Sistem Bilgisi', 'Komut Satırı'];

let active = 0;
let live = false;
let platform = 'windows';
let query = '';
const G = 1024 ** 3;
let data = { os: 'Windows 11 Pro', host: 'PELORUS-PC', kernel: '24H2 (26100.9876)', arch: 'x64', uptime: 310020, cpu: 12, cpu_name: 'Intel Core Ultra 7 155H', cores: 22, ram_total: 16 * G, ram_used: 6.7 * G, disks: [{ name: 'C:', total: 200 * G, used: 56.3 * G }, { name: 'D:', total: 931 * G, used: 320 * G }, { name: 'E:', total: 1800 * G, used: 120 * G }], networks: ['Wi-Fi 6E AX211'] };
const hist = [[], [], [], []];
const colors = ['#00baff', '#ad60ff', '#20df80', '#ff9b32'];

const esc = (x) => String(x ?? '—').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const gb = (x) => (x / G).toFixed(1) + ' GB';
const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);
const pairs = (items) => `<dl>${items.map(([a, b]) => `<dt>${esc(a)}</dt><dd>${esc(b)}</dd>`).join('')}</dl>`;
const card = (title, body, cls = '') => `<section class="panel ${cls}"><h2>${title}</h2>${body}</section>`;
const btn = (label, i) => `<button class="action" data-nav="${i}">${label} ›</button>`;

function metrics() {
  const d = data.disks[0] || {};
  return [data.cpu, pct(data.ram_used, data.ram_total), data.disks[0] ? pct(d.used, d.total) : 0, live ? null : 18];
}
function performance() {
  return `<div class="metrics">${metrics().map((v, i) => {
    let h = hist[i];
    const points = h.map((x, j) => `${j * 160 / Math.max(1, h.length - 1)},${65 - Math.min(100, x) * 0.58}`).join(' ');
    return `<div class="metric" style="--accent:${colors[i]}"><h3>${['CPU', 'RAM', 'Disk', 'GPU'][i]}</h3><div class="ring" style="--p:${v === null ? 0 : v}%"><strong>${v === null ? '—' : Math.round(v) + '%'}</strong></div><small>${[data.cores + ' iş parçacığı', gb(data.ram_used) + ' / ' + gb(data.ram_total), data.disks[0] ? gb(data.disks[0].used) + ' / ' + gb(data.disks[0].total) : '—', live ? 'Veri sağlayıcı gerekli' : '1.2 / 6.0 GB'][i]}</small><svg viewBox="0 0 160 70" preserveAspectRatio="none"><polyline points="${points}" fill="none" stroke="currentColor" stroke-width="2"/></svg></div>`;
  }).join('')}</div>`;
}
function overview() {
  return `<div class="dashboard">
    <div class="top">
      ${card('Sistem Özeti', `<p>Genel durum, sürüm ve temel bilgiler</p><div class="overview"><div class="os-art"><div class="windows-logo"><i></i><i></i><i></i><i></i></div><b>${esc(platform === 'pelorus' ? 'PELORUS OS' : data.os)}</b></div>${pairs([['OS Sürümü', platform === 'pelorus' ? 'Sağlayıcı bağlı değil' : data.os], ['Build', data.kernel], ['Mimari', data.arch], ['Bilgisayar Adı', data.host], ['Çalışma Süresi', Math.floor(data.uptime / 86400) + ' gün ' + Math.floor(data.uptime % 86400 / 3600) + ' saat']])}</div>`)}
      ${card('Performans <small>(Gerçek Zamanlı)</small>', performance())}
    </div>
    <div class="middle">${card('▣ Donanım', hardware() + btn('Donanım Envanteri', 1))}${card('♢ Sistem Koruması', security() + btn('Koruma Ayarları', 4))}${card('ⓘ Sistem Bilgileri', pairs([['İşletim Sistemi', data.os], ['Mimari', data.arch], ['Toplam Bellek', gb(data.ram_total)], ['Çekirdek / İzlek', data.cores]]) + btn('Gelişmiş Ayarlar', 6))}</div>
    <div class="bottom">${card('◎ Ağ', network() + btn('Ağ Detayları', 8))}${card('▤ Disk Kullanımı', disks() + btn('Disk Yönetimi', 9))}${card('▦ Hızlı Araçlar', tools())}</div>
  </div>`;
}
function hardware() {
  return pairs([['CPU', data.cpu_name], ['İş parçacığı', data.cores], ['RAM', gb(data.ram_total)], ['GPU', live ? 'Algılanmadı' : 'NVIDIA RTX 4050 (örnek)'], ['BIOS / TPM', 'Sağlayıcı gerekli']]);
}
function security() {
  return `<div class="status">${live ? '◉ Doğrulama gerekli' : '✓ Örnek güvenlik durumu'}</div>${pairs(['Secure Boot', 'TPM 2.0', 'Defender', 'Firewall', 'UAC', 'BitLocker'].map((x) => [x, live ? 'Doğrulanmadı' : 'Örnek veri']))}`;
}
function network() {
  return pairs([['Adaptörler', data.networks.join(', ') || '—'], ['IP / DNS', live ? 'Sağlayıcı gerekli' : '192.168.1.45 / 1.1.1.1 (örnek)']]);
}
function disks() {
  return data.disks.map((d) => `<div class="drive"><div>${esc(d.name)} <span>${gb(d.used)} / ${gb(d.total)}</span></div><progress max="100" value="${pct(d.used, d.total)}"></progress></div>`).join('');
}
function tools() {
  const icons = ['▤', '⚙', '▦', '◷', '▧', '▣', 'ⓘ', '›_'];
  return `<div class="tools">${toolNames.map((x, i) => `<button data-tool="${i}"><b>${icons[i]}</b>${x}</button>`).join('')}</div>`;
}
function detail() {
  if (active === 0) return overview();
  const content = [
    null,
    hardware(),
    '<p>Kurulu uygulama envanteri için Windows sağlayıcısı henüz bağlanmadı.</p>',
    '<p>SetupAPI sağlayıcısı henüz bağlanmadı.</p>',
    security(),
    performance() + disks(),
    '<p>Bilgisayar adı, kullanıcı profilleri, sanal bellek ve ortam değişkenleri için yönetim sağlayıcısı gerekli.</p>',
    '<p>Boot ve kurtarma sağlayıcısı henüz bağlanmadı.</p>',
    network(),
    tools() + disks(),
  ][active];
  return card(modules[active][1], content, 'detail');
}
function render() {
  const nav = modules.map((m, i) => ({ ...m, i })).filter((m) => (m[1] + ' ' + m[2]).toLocaleLowerCase('tr').includes(query));
  document.querySelector('#nav').innerHTML = nav.map((m) => `<button class="nav ${active === m.i ? 'selected' : ''}" data-nav="${m.i}"><b>${m[0]}</b><span>${m[1]}<small>${m[2]}</small></span></button>`).join('') + '<div class="sidebrand">PELORUS<br><small>System Properties v0.1</small></div>';
  document.querySelector('#content').innerHTML = (platform === 'pelorus' ? `<div class="notice">PELORUS OS sağlayıcısı bağlı değil. Aşağıdaki veriler Windows/önizleme kaynağındandır.</div>` : '') + (active === 0 ? overview() : detail());
  document.querySelector('#status').textContent = (live ? '● Yerel sistem verisi' : '◉ DEMO — örnek veriler') + '  |  CPU ' + Math.round(data.cpu) + '%  ·  RAM ' + pct(data.ram_used, data.ram_total) + '%';
  document.querySelectorAll('[data-platform]').forEach((b) => b.classList.toggle('selected', b.dataset.platform === platform));
}
function modal(s) { document.querySelector('#message').textContent = s; document.querySelector('#modal').showModal(); }
const app = document.querySelector('#app');
app.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.nav !== undefined) { active = Number(b.dataset.nav); render(); }
  else if (b.dataset.platform) { platform = b.dataset.platform; render(); }
  else if (b.dataset.tool !== undefined) modal(toolNames[Number(b.dataset.tool)] + ': Bu yönetim aracı henüz işletim sistemine bağlanmadı.');
  else if (b.id === 'theme') document.body.classList.toggle('light');
  else if (b.id === 'about') modal('PELORUS System Properties 0.1 — Rust + Tauri + JavaScript.');
  else if (b.id === 'close') document.querySelector('#modal').close();
  else if (b.id === 'export') { const a = document.createElement('a'); const u = URL.createObjectURL(new Blob([JSON.stringify({ source: live ? 'local' : 'demo', data }, null, 2)], { type: 'application/json' })); a.href = u; a.download = 'pelorus-report.json'; a.click(); setTimeout(() => URL.revokeObjectURL(u), 1000); }
});
document.querySelector('#close').addEventListener('click', () => document.querySelector('#modal').close());
const search = document.querySelector('#search');
search.addEventListener('input', (e) => { query = e.target.value.toLocaleLowerCase('tr'); render(); });
document.addEventListener('keydown', (e) => { if (e.ctrlKey && e.key === 'f') { e.preventDefault(); search.focus(); } });

async function tick() {
  try {
    if (window.__TAURI_INTERNALS__) { data = await invoke('snapshot'); if (!live) { hist.forEach((h) => h.splice(0)); live = true; } }
  } catch (e) { live = false; console.warn(e); }
  metrics().forEach((v, i) => { if (v !== null) { hist[i].push(v); if (hist[i].length > 35) hist[i].shift(); } });
  render();
  setTimeout(tick, 2000);
}
tick();
