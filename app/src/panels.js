// Turns one reading from the engine into the six Status panels. Nothing is made up:
// a value the Mac does not report is left out.
import { bytes, ram, rate, pct, fahrenheit, title } from './format.js';

const BLUE = '#7aa7f0', PINK = '#ED6082', TEAL = '#2fae9a', GREY = '#8d9db0';

export function panels(s, apps) {
  const disk = s.disks?.find((d) => d.mount === '/') ?? s.disks?.[0];
  const mem = s.memory;
  const cpu = s.cpu;
  const bat = s.batteries?.[0];
  const net = (s.network ?? []).reduce((t, n) => ({ rx: t.rx + n.rx_rate_mbs, tx: t.tx + n.tx_rate_mbs }), { rx: 0, tx: 0 });
  const bt = (s.bluetooth ?? []).filter((d) => d.connected);
  const temp = fahrenheit(s.thermal?.cpu_temp);
  const batTemp = fahrenheit(s.thermal?.battery_temp);
  const free = disk ? disk.total - disk.used : NaN;

  return [
    disk && {
      k: 'disk', icon: 'disk', name: 'Disk', summary: `${bytes(free)} free`,
      ring: { parts: [[disk.used_percent, PINK]], big: bytes(free), small: `free of ${bytes(disk.total)}` },
      legend: [[PINK, 'Used', bytes(disk.used)], ['var(--off)', 'Free', bytes(free)]],
      notes: [
        ['Drive check', title(disk.smart_status), disk.smart_status === 'verified' ? 'macOS reports no problems with this drive.' : 'Back up this drive and check it in Disk Utility.'],
        ['Trash', s.trash_size > 0 ? bytes(s.trash_size) : '—', s.trash_size > 0 ? 'Emptying is permanent. Look inside first.' : 'No size reported for the Trash.'],
      ],
    },
    mem && {
      k: 'mem', icon: 'mem', name: 'Memory', summary: `${pct(mem.used_percent)} in use`,
      ring: { parts: [[mem.used_percent, BLUE]], big: ram(mem.used), small: `of ${ram(mem.total)} in use` },
      legend: [[BLUE, 'In use', ram(mem.used)], ['var(--off)', 'Available', ram(mem.available)], [GREY, 'Cached files', ram(mem.cached)]],
      notes: [
        ['Pressure', title(mem.pressure), mem.pressure === 'normal' ? 'Your Mac has room. Nothing to do.' : 'Closing apps you are not using will help.'],
        ['Swap', bytes(mem.swap_used), 'Disk space used as extra memory.'],
      ],
      list: { title: 'Using the most memory', col: 'Memory', rows: apps.memory.map((a) => [a.name, ram(a.memory)]) },
    },
    bat && {
      k: 'bat', icon: 'bat', name: 'Battery', summary: `${pct(bat.percent)}${bat.time_left ? ` · ${bat.time_left}` : ''}`,
      ring: { parts: [[bat.percent, TEAL]], big: pct(bat.percent), small: bat.status },
      legend: [[TEAL, 'Time left', bat.time_left || '—'], [GREY, 'Charge cycles', String(bat.cycle_count)]],
      notes: [
        ['Health', bat.capacity > 0 ? pct(bat.capacity) : '—', `macOS rates it ${bat.health || 'unknown'}.`],
        ['Temperature', batTemp ?? '—', 'Battery temperature.'],
      ],
    },
    cpu && {
      k: 'cpu', icon: 'cpu', name: 'Processor', summary: `${pct(cpu.usage)}${temp ? ` · ${temp}` : ''}`,
      ring: { parts: [[cpu.usage, PINK]], big: pct(cpu.usage), small: 'processor load' },
      legend: [[PINK, 'In use', pct(cpu.usage)], [GREY, 'Cores', String(cpu.core_count)]],
      notes: [
        ['Load', cpu.load1.toFixed(1), 'Tasks running or waiting, last minute.'],
        ['Running since', s.uptime, 'A restart now and then clears stuck tasks.'],
      ],
      list: { title: 'Using the most processor', col: 'CPU', rows: apps.cpu.map((a) => [a.name, `${a.cpu.toFixed(1)}%`]) },
    },
    {
      k: 'net', icon: 'net', name: 'Network', summary: `↓ ${rate(net.rx)}`,
      ring: { parts: [[50, BLUE], [50, PINK]], big: rate(net.rx), small: 'down' },
      legend: [[BLUE, 'Download', rate(net.rx)], [PINK, 'Upload', rate(net.tx)]],
      notes: [
        ['Connection', s.network?.length ? 'Active' : 'Idle', s.network?.[0]?.name ? `Using ${s.network[0].name}.` : 'No data is passing.'],
        ['Proxy or VPN', s.proxy?.enabled ? 'On' : 'Off', s.proxy?.enabled ? 'Traffic goes through a proxy or VPN.' : 'Traffic goes out directly.'],
      ],
    },
    {
      k: 'dev', icon: 'dev', name: 'Devices', summary: `${bt.length} connected`,
      ring: { parts: bt.length ? [[100, TEAL]] : [], big: String(bt.length), small: 'connected' },
      legend: bt.map((d) => [TEAL, d.name, d.battery || '']),
      notes: [
        ['Bluetooth devices', String(s.bluetooth?.length ?? 0), 'Paired with this Mac.'],
        ['External drives', String((s.disks ?? []).filter((d) => d.external).length), 'Drives plugged in now.'],
      ],
    },
  ].filter(Boolean);
}
