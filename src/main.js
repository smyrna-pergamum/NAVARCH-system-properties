import { invoke } from '@tauri-apps/api/core';
import './style.css';

const modules = [
  ['⌂', 'System Overview', 'General status and basic info'],
  ['▣', 'Hardware', 'System components and inventory'],
  ['▤', 'Software', 'Installed software and licenses'],
  ['▧', 'Device Manager', 'Devices, drivers and status'],
  ['♢', 'System Protection', 'Security and integrity'],
  ['⌁', 'Performance', 'Resource usage and graphs'],
  ['⚙', 'Advanced Settings', 'System, user and environment'],
  ['↻', 'Startup and Recovery', 'Boot and recovery'],
  ['◎', 'Network', 'Connections, IP and traffic'],
  ['▦', 'Tools', 'Management and system tools'],
];
const toolNames = ['Event Viewer', 'Services', 'Registry', 'Task Scheduler', 'Device Manager', 'Disk Management', 'System Info', 'Command Line'];

let active = 0;
let live = false;
let platform = 'windows';
let query = '';
const G = 1024 ** 3;
let data = { os: 'Windows 11 Pro', host: 'DESKTOP-7K2Q9M', kernel: '24H2 (26100.9876)', arch: 'x64', uptime: 310020, cpu: 12, cpu_name: 'Intel Core Ultra 7 155H', cores: 22, ram_total: 16 * G, ram_used: 6.7 * G, disks: [{ name: 'C:', total: 200 * G, used: 56.3 * G }, { name: 'D:', total: 931 * G, used: 320 * G }, { name: 'E:', total: 1800 * G, used: 120 * G }], networks: ['Wi-Fi 6E AX211'] };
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
    return `<div class="metric" style="--accent:${colors[i]}"><h3>${['CPU', 'RAM', 'Disk', 'GPU'][i]}</h3><div class="ring" style="--p:${v === null ? 0 : v}%"><strong>${v === null ? '—' : Math.round(v) + '%'}</strong></div><small>${[data.cores + ' threads', gb(data.ram_used) + ' / ' + gb(data.ram_total), data.disks[0] ? gb(data.disks[0].used) + ' / ' + gb(data.disks[0].total) : '—', live ? 'Data provider required' : '1.2 / 6.0 GB'][i]}</small><svg viewBox="0 0 160 70" preserveAspectRatio="none"><polyline points="${points}" fill="none" stroke="currentColor" stroke-width="2"/></svg></div>`;
  }).join('')}</div>`;
}
function overview() {
  return `<div class="dashboard">
    <div class="top">
      ${card('System Overview', `<p>General status, version and basic info</p><div class="overview"><div class="os-art"><div class="windows-logo"><i></i><i></i><i></i><i></i></div><b>${esc(data.os)}</b></div>${pairs([['OS Version', data.os], ['Build', data.kernel], ['Architecture', data.arch], ['Computer Name', data.host], ['Uptime', Math.floor(data.uptime / 86400) + ' days ' + Math.floor(data.uptime % 86400 / 3600) + ' hours']])}</div>`)}
      ${card('Performance <small>(Live)</small>', performance())}
    </div>
    <div class="middle">${card('Hardware', hardware() + btn('Hardware Inventory', 1))}${card('System Protection', security() + btn('Protection Settings', 4))}${card('System Info', pairs([['Operating System', data.os], ['Architecture', data.arch], ['Total Memory', gb(data.ram_total)], ['Core / Thread', data.cores]]) + btn('Advanced Settings', 6))}</div>
    <div class="bottom">${card('Network', network() + btn('Network Details', 8))}${card('Disk Usage', disks() + btn('Disk Management', 9))}${card('Quick Tools', tools())}</div>
  </div>`;
}
function hardware() {
  return pairs([['CPU', data.cpu_name], ['Threads', data.cores], ['RAM', gb(data.ram_total)], ['GPU', live ? 'Not detected' : 'NVIDIA RTX 4050 (sample)'], ['BIOS / TPM', 'Provider required']]);
}
function security() {
  return `<div class="status">${live ? '◉ Validation required' : '✓ Sample security status'}</div>${pairs(['Secure Boot', 'TPM 2.0', 'Defender', 'Firewall', 'UAC', 'BitLocker'].map((x) => [x, live ? 'Not validated' : 'Sample data']))}`;
}
function network() {
  return pairs([['Adapters', data.networks.join(', ') || '—'], ['IP / DNS', live ? 'Data provider required' : '192.168.1.45 / 1.1.1.1 (sample)']]);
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
    '<p>Windows provider not connected yet for the installed software inventory.</p>',
    '<p>SetupAPI provider not connected yet.</p>',
    security(),
    performance() + disks(),
    '<p>Management provider required for computer name, user profiles, virtual memory and environment variables.</p>',
    '<p>Boot and recovery provider not connected yet.</p>',
    network(),
    tools() + disks(),
  ][active];
  return card(modules[active][1], content, 'detail');
}
function render() {
  const nav = modules.map((m, i) => ({ ...m, i })).filter((m) => (m[1] + ' ' + m[2]).toLocaleLowerCase('en').includes(query));
  document.querySelector('#nav').innerHTML = nav.map((m) => `<button class="nav ${active === m.i ? 'selected' : ''}" data-nav="${m.i}"><b>${m[0]}</b><span>${m[1]}<small>${m[2]}</small></span></button>`).join('') + '<div class="sidebrand">System Properties<br><small>v0.1</small></div>';
  document.querySelector('#content').innerHTML = (active === 0 ? overview() : detail());
  document.querySelector('#status').textContent = (live ? '● Local system data' : '◉ DEMO — sample data') + '  |  CPU ' + Math.round(data.cpu) + '%  ·  RAM ' + pct(data.ram_used, data.ram_total) + '%';
  document.querySelectorAll('[data-platform]').forEach((b) => b.classList.toggle('selected', b.dataset.platform === platform));
}
function modal(s) { document.querySelector('#message').textContent = s; document.querySelector('#modal').showModal(); }
const app = document.querySelector('#app');
app.addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.nav !== undefined) { active = Number(b.dataset.nav); render(); }
  else if (b.dataset.platform) { platform = b.dataset.platform; render(); }
  else if (b.dataset.tool !== undefined) modal(toolNames[Number(b.dataset.tool)] + ': This management tool is not connected to the operating system yet.');
  else if (b.id === 'theme') document.body.classList.toggle('light');
  else if (b.id === 'about') modal('System Properties 0.1 — Rust + Tauri + JavaScript.');
  else if (b.id === 'close') document.querySelector('#modal').close();
  else if (b.id === 'export') { const a = document.createElement('a'); const u = URL.createObjectURL(new Blob([JSON.stringify({ source: live ? 'local' : 'demo', data }, null, 2)], { type: 'application/json' })); a.href = u; a.download = 'system-properties-report.json'; a.click(); setTimeout(() => URL.revokeObjectURL(u), 1000); }
});
document.querySelector('#close').addEventListener('click', () => document.querySelector('#modal').close());
const search = document.querySelector('#search');
search.addEventListener('input', (e) => { query = e.target.value.toLowerCase(); render(); });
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
