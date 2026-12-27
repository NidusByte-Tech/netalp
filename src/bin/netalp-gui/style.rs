//! The app's stylesheet in Netalp's brand colors: Navy #072043 on Frost
//! #EDF1F7 (light) and Frost on Midnight #111A27 (dark), plus a blue accent
//! (`--accent` for fills, `--hl` for lines and links) and status colors
//! (`--ok`, `--warn`, `--bad`), which the interface adds to the brand guide.

pub const CSS: &str = r#"
html, body { margin: 0; padding: 0; height: 100%; overflow: hidden; }
* { box-sizing: border-box; }

.app {
  --bg:#DCE3ED; --panel:#F6F8FB; --raise:#EAEFF5; --line:#CBD4E0; --text:#072043;
  --muted:#3F5270; --faint:#55667F; --accent:#1F66DB; --accent-fg:#FFFFFF; --hl:#1F66DB; --ok:#11875A; --warn:#A86A00; --bad:#C73545;
  --soft:rgba(31,102,219,.09); --soft2:rgba(31,80,160,.14); --field:#FFFFFF; --hover:#E1E7F0;
  --bar:#AFBBCC; --bar-hi:#1F66DB;
  width: 100%; height: 100vh; display: flex; flex-direction: column; position: relative;
  background: var(--bg); color: var(--text);
  font-family: 'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, 'Ubuntu', 'Cantarell', sans-serif;
  font-size: 14px; line-height: 1.4; overflow: hidden;
}
.app.dark {
  --bg:#0B121C; --panel:#111A27; --raise:#172234; --line:#26344A; --text:#EDF1F7;
  --muted:#AEB9C9; --faint:#8F9BAD; --accent:#2B70E4; --accent-fg:#FFFFFF; --hl:#3D8BFF; --ok:#3FCF8E; --warn:#F2B84B; --bad:#F0616D;
  --soft:rgba(61,139,255,.12); --soft2:rgba(110,160,240,.22); --field:#0D1520; --hover:#1C2A3E;
  --bar:#4A5970; --bar-hi:#3D8BFF;
}

a { color: var(--text); text-decoration: underline; cursor: pointer; }
a:hover { color: var(--hl); }
button { font-family: inherit; cursor: pointer; }
input { font-family: inherit; }

/* title bar */
.titlebar { height: 52px; flex: none; display: flex; align-items: center; gap: 2px; padding-left: 18px; }
.titlebar .logo { height: 52px; display: flex; align-items: center; padding-right: 22px; }
.app.dark input:focus { background: #EDF1F7; color: #072043; }
.titlebar .drag { flex: 1; min-width: 0; height: 52px; display: flex; align-items: center; justify-content: flex-end; gap: 8px; padding: 0 12px; font-size: 12.5px; color: var(--muted); }
.nav { display: flex; align-items: center; justify-content: center; height: 32px; padding: 0 14px; border-radius: 99px; border: 0; background: transparent; color: var(--muted); font-size: 13.5px; font-weight: 600; white-space: nowrap; flex: none; }
.nav:hover { background: var(--hover); color: var(--text); }
.nav.on, .nav.on:hover { background: var(--text); color: var(--bg); }
.find { width: 148px; height: 32px; padding: 0 8px 0 11px; border-radius: 99px; border: 1px solid var(--line); background: var(--panel); color: var(--faint); font-size: 13px; display: flex; align-items: center; gap: 8px; flex: none; margin-right: 6px; }
.find:hover { background: var(--hover); }
.kbd { font-size: 11px; padding: 1px 6px; border-radius: 6px; background: var(--soft2); white-space: nowrap; }
.dot { width: 7px; height: 7px; border-radius: 99px; background: var(--hl); flex: none; }
.dot.busy { background: transparent; border: 1.5px solid var(--hl); }
.tools { display: flex; gap: 2px; align-items: center; margin-right: 4px; flex: none; }
.tool { width: 34px; height: 32px; border-radius: 9px; border: 0; background: transparent; padding: 0; display: flex; align-items: center; justify-content: center; }
.tool:hover { background: var(--hover); }
.tool.on { background: var(--soft2); }
.wbtn { width: 44px; height: 52px; flex: none; padding: 0; border: 0; background: transparent; color: var(--muted); display: flex; align-items: center; justify-content: center; }
.wbtn:hover { background: var(--hover); color: var(--text); }
.wbtn.x:hover { background: var(--bad); }

/* body */
.body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.tabs { display: flex; gap: 22px; height: 38px; flex: none; padding: 0 39px; }
.tab { border: 0; background: transparent; padding: 0; height: 38px; color: var(--muted); font-size: 13.5px; font-weight: 600; display: flex; flex-direction: column; align-items: center; justify-content: space-between; white-space: nowrap; }
.tab span:first-child { padding-top: 8px; }
.tab .bar { width: 100%; height: 3px; border-radius: 3px 3px 0 0; background: transparent; }
.tab:hover, .tab.on { color: var(--text); }
.tab.on .bar { background: var(--hl); }
.main { flex: 1; min-height: 0; margin: 0 12px 12px; background: var(--panel); border: 1px solid var(--line);
  border-radius: 16px; overflow: hidden; display: flex; flex-direction: column; position: relative; }
.main.dash { background: transparent; border: 0; border-radius: 0; }

/* page search */
.veil { position: absolute; left: 0; top: 0; width: 100%; height: 100%; background: rgba(5,10,18,.55); display: flex; justify-content: center; align-items: flex-start; padding-top: 90px; }
.palette { width: 480px; background: var(--panel); border: 1px solid var(--line); border-radius: 16px; padding: 10px; display: flex; flex-direction: column; gap: 2px; }
.search.big { width: 100%; padding: 0 6px 8px 8px; }
.hit { height: 38px; padding: 0 12px; border: 0; border-radius: 9px; background: transparent; color: var(--text); font-size: 14px; display: flex; align-items: center; gap: 10px; }
.hit:hover { background: var(--hover); }
.hit.on { background: var(--soft2); }

/* dashboard */
.board { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; }
.line { display: flex; gap: 10px; min-height: 0; }
.tile { background: var(--panel); border: 1px solid var(--line); border-radius: 16px; padding: 12px 18px 16px; min-width: 0; display: flex; flex-direction: column; }
.tile.click { cursor: pointer; }
.tile.click:hover { background: var(--raise); }
.tile .cap { margin: 0; font-size: 12.5px; letter-spacing: .01em; text-transform: none; }
.tile .top, .tile > .cap { height: 30px; flex: none; }
.tile > .cap { display: flex; align-items: center; }
.tile .top { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.tile .fig { font-size: 25px; font-weight: 650; letter-spacing: -.02em; white-space: nowrap; line-height: 1.2; }
.tile .fig .u { font-size: 13px; font-weight: 400; letter-spacing: 0; color: var(--faint); }
.tile .more { font-size: 13px; font-weight: 600; color: var(--hl); }
.hero { font-size: 32px; font-weight: 650; letter-spacing: -.03em; line-height: 1.15; margin-top: 8px; }
.herosub { font-size: 14px; color: var(--muted); margin-top: 5px; }
.pill { display: flex; align-items: center; gap: 7px; padding: 4px 12px; border-radius: 99px; border: 1px solid var(--line); font-size: 12.5px; font-weight: 600; color: var(--muted); white-space: nowrap; }
.pill .dot { background: var(--faint); }
.pill.ok { color: var(--ok); border-color: var(--ok); } .pill.ok .dot { background: var(--ok); }
.pill.bad { color: var(--bad); border-color: var(--bad); } .pill.bad .dot { background: var(--bad); }
.way { display: flex; align-items: flex-start; }
.stop { width: 92px; flex: none; display: flex; flex-direction: column; align-items: center; gap: 7px; font-size: 12.5px; color: var(--muted); text-align: center; }
.stop .box { width: 46px; height: 46px; border-radius: 15px; background: var(--raise); border: 1px solid var(--line); display: flex; align-items: center; justify-content: center; }
.stop.end .box { background: var(--accent); border-color: var(--accent); }
.stop.cut .box { background: transparent; border: 1.5px dashed var(--bad); }
.leg { flex: 1; min-width: 20px; margin: 0 -18px; padding-top: 2px; text-align: center; font-size: 12px; color: var(--muted); }
.leg .ms { height: 19px; }
.leg .rail { height: 3px; border-radius: 3px; background: var(--line); }
.leg.on .rail { background: var(--hl); }
.leg.cut .rail { height: 0; border-radius: 0; background: transparent; border-top: 3px dashed var(--bad); }
.leg.cut .ms { color: var(--bad); font-weight: 600; }
.finding { display: flex; align-items: center; gap: 9px; font-size: 13px; min-height: 26px; }
.finding .dot.ok { background: var(--ok); } .finding .dot.bad { background: var(--bad); } .finding .dot.skip { background: var(--faint); }
.quick { flex: 1; min-width: 0; display: flex; flex-direction: column; justify-content: space-between; align-items: flex-start; gap: 10px; padding: 13px 14px; border-radius: 13px; border: 1px solid var(--line); background: var(--raise); color: var(--text); font-size: 13.5px; font-weight: 600; text-align: left; }
.quick:hover { background: var(--hover); }
.quick.pri, .quick.pri:hover { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
.quick.off { opacity: .5; cursor: default; }
.minibars { display: flex; align-items: flex-end; gap: 6px; height: 46px; }
.minibars div { flex: 1; min-height: 3px; border-radius: 4px; background: var(--bar); }
.minibars div.now { background: var(--hl); }

.head > * { margin-left: 10px; }
.head > .titles { margin-left: 0; }
/* z-index: Blitz lets content scrolled up behind the head take its clicks. */
.head { display: flex; align-items: center; padding: 16px 26px 14px; flex: none; position: relative; z-index: 1; }
.head .titles { flex: 1; min-width: 0; }
.head h1 { margin: 0; font-size: 21px; font-weight: 600; }
.head p { margin: 3px 0 0; font-size: 13px; color: var(--muted); }
.content { flex: 1; min-height: 0; overflow-y: auto; padding: 0 26px 8px; display: flex; flex-direction: column; }

/* about */
.about .brand { flex: none; flex-direction: row; align-items: center; padding: 22px 26px; }
.about .brand .who { flex: 1; min-width: 0; margin-left: 24px; }
.about .brand .btn { margin-left: 10px; }
.about .name { font-size: 30px; font-weight: 650; letter-spacing: -.03em; line-height: 1.2; }
.about .ver { margin-left: 12px; padding: 1px 10px; border-radius: 99px; border: 1px solid var(--hl); color: var(--hl); font-size: 12.5px; font-weight: 600; }
.about .motto { font-size: 16px; margin: 2px 0 3px; }
.about .promise { flex: 1; padding: 16px 18px; }
.about .promise .t { font-size: 15px; font-weight: 600; margin: 9px 0 2px; }
.about .h { font-size: 15px; font-weight: 600; }
.about a { color: var(--hl); text-decoration: none; }
.about a:hover { text-decoration: underline; }
.about .facts .h { margin-bottom: 8px; }
.about .facts .r { display: flex; align-items: center; justify-content: space-between; height: 46px; flex: none; border-top: 1px solid var(--line); font-size: 13.5px; color: var(--muted); }
.about .facts .r b { font-weight: 400; color: var(--text); }
.about .lic { margin: 10px 0 0; font-size: 14px; line-height: 1.9; }
.about .foot { flex: none; display: flex; justify-content: center; font-size: 12.5px; color: var(--faint); padding: 2px 0; }

/* segmented tabs */
.seg { display: flex; gap: 2px; padding: 2px; height: 34px; border-radius: 10px; background: var(--raise); border: 1px solid var(--line); flex: none; }
.seg button { height: 28px; line-height: 18px; padding: 0 14px; border-radius: 7px; border: 1px solid transparent; background: transparent;
  color: var(--muted); font-size: 13px; font-weight: 600; display: flex; align-items: center; justify-content: center; }
.seg button:hover { color: var(--text); }
.seg button.on { background: var(--soft2); color: var(--text); border-color: transparent; }

/* groups and rows */
.cap { font-size: 12.5px; font-weight: 600; color: var(--faint); margin: 0 0 8px; }
.caprow { display: flex; align-items: center; gap: 10px; margin: 0 0 8px; }
.caprow .cap { margin: 0; flex: 1; }
.group { background: var(--raise); border: 1px solid var(--line); border-radius: 12px; overflow: hidden; }
.row { display: flex; align-items: center; gap: 14px; min-height: 44px; padding: 6px 16px; border-top: 1px solid var(--line); }
.row.first, .group > .row:first-child { border-top: 0; }
.row.click:hover { background: var(--hover); }
.row .grow { flex: 1; min-width: 0; }
.lbl { font-size: 14px; }
.sub { font-size: 12.5px; color: var(--muted); margin-top: 1px; }
.val { font-size: 13px; color: var(--muted); }
.adapters .adlist { flex: 1; }
.adapters .addetail { flex: 1.5; }
.adlist .row { cursor: default; }
.adlist .row.sel, .adlist .row.sel:hover { background: var(--soft2); }
.adlist .row.down { opacity: .6; }
.pings { display: flex; align-items: flex-end; gap: 4px; height: 84px; }
.pings .c { flex: 1; min-width: 2px; height: 100%; display: flex; align-items: flex-end; }
.pings .b { width: 100%; border-radius: 3px 3px 0 0; background: var(--bar); }
.pings .b.hi { background: var(--bar-hi); }
.pings .b.lost { height: 0; border-top: 2px dashed var(--faint); border-radius: 0; }
.pings .b.wait { height: 3px; background: var(--soft2); }
.hops .row { gap: 12px; min-height: 36px; font-size: 13px; }
.hops .row.hd { font-size: 12px; color: var(--faint); min-height: 32px; }
.hops .row.dim { color: var(--faint); }
.hops .n { width: 34px; flex: none; }
.hops .a { width: 150px; flex: none; }
.hops .ms { width: 70px; flex: none; text-align: right; }
.bench .row { gap: 12px; min-height: 44px; font-size: 13px; }
.bench .row.hd { font-size: 12px; color: var(--faint); min-height: 32px; }
.bench .n { width: 16px; flex: none; }
.bench .row:not(.hd) { min-height: 52px; }
.bench .who { width: 190px; flex: none; white-space: nowrap; overflow: hidden; }
.bench .who .top, .named { display: flex; align-items: center; min-width: 0; }
.bench .who .tag, .named .tag { margin-left: 8px; }
.bench .addr { color: var(--faint); font-size: 12px; margin-top: 1px; }
.bench .num { width: 62px; flex: none; text-align: right; }
.bench .num.w { width: 82px; }
.meter { height: 6px; border-radius: 3px; background: var(--soft2); overflow: hidden; }
.meter > div { height: 100%; background: var(--bar-hi); border-radius: 3px; }
.hbar { height: 8px; border-radius: 4px; background: var(--bar); }
.hbar.hi { background: var(--bar-hi); }
.tag.line { background: transparent; border: 1px solid var(--line); }
.switch.sm { width: 32px; height: 18px; }
.switch.sm .knob { top: 3px; left: 3px; width: 12px; height: 12px; }
.switch.sm.on .knob { left: 17px; }
.hostlist .row { gap: 12px; min-height: 42px; }
.hostlist .row.off .lbl, .hostlist .row.off .mono { opacity: .55; }
.hostlist .lock { width: 32px; flex: none; text-align: center; color: var(--faint); }
.iconbtn { width: 22px; height: 22px; flex: none; border: 0; background: transparent; border-radius: 6px; padding: 0; display: flex; align-items: center; justify-content: center; }
.iconbtn:hover { background: var(--hover); }
.devlist .row { gap: 12px; min-height: 42px; font-size: 13px; }
.devlist .row.hd { font-size: 12px; color: var(--faint); min-height: 32px; }
.devlist .row.dim { opacity: .6; }
.devlist .ip { width: 108px; flex: none; }
.devlist .mac { width: 176px; flex: none; display: flex; align-items: center; gap: 6px; }
.devlist .pm { font-size: 11.5px; color: var(--faint); }
.devlist .st { width: 140px; flex: none; text-align: right; }
.devlist .pen { width: 24px; flex: none; }
.devlist .note { font-size: 12px; }
.naming { padding: 12px 16px; border-top: 1px solid var(--line); background: var(--soft); }
.naming .who { display: flex; align-items: center; margin-bottom: 8px; }
.naming .router { flex: 1; margin-left: 12px; font-size: 12.5px; color: var(--faint); }
.naming .pm { margin-left: 6px; }
.naming .edit { display: flex; align-items: center; }
.naming .edit .field { flex: 1; margin-left: 12px; }
.naming .edit .btn { margin-left: 8px; }
.ell { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex: 0 1 auto; }
.ethtab .row { gap: 12px; min-height: 40px; font-size: 13px; }
.ethtab .row.hd { font-size: 12px; color: var(--faint); min-height: 32px; }
.ethtab .num { width: 130px; flex: none; text-align: right; }
.stat .v.big { font-size: 20px; }
.usage { padding: 14px 16px 10px; }
.usage .bars { display: flex; align-items: flex-end; gap: 4px; height: 120px; }
.usage .bars.labels { height: auto; margin-top: 4px; }
.usage .bar { flex: 1; min-width: 0; height: 100%; display: flex; align-items: flex-end; justify-content: center; }
.usage .bars.labels .bar { height: auto; justify-content: center; font-size: 10.5px; color: var(--faint); }
.usage .fill { width: 100%; max-width: 36px; min-height: 2px; background: var(--bar-hi); border-radius: 3px 3px 0 0; }
.hist .row { gap: 12px; font-size: 13px; }
.tag.bad { background: transparent; border: 1px solid var(--line); color: var(--muted); }
.hist .row.click { cursor: pointer; }
.hist .time { width: 44px; flex: none; color: var(--faint); }
.histdetail { white-space: pre-wrap; padding: 10px 16px 12px 72px; font-size: 12px; color: var(--muted); border-top: 1px solid var(--line); }
.apps .row { gap: 12px; font-size: 13px; }
.apps .row.click { cursor: pointer; }
.apps .split { width: 110px; flex: none; text-align: right; }
.conns { padding: 6px 16px 10px 28px; font-size: 12px; color: var(--muted); border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); }
.conns .c { display: flex; gap: 12px; line-height: 22px; }
.conns .a { flex: 1; min-width: 0; }
.conns .x { width: 40px; flex: none; text-align: right; }
.conns .w { width: 110px; flex: none; }
.stat.on { border-color: var(--hl); background: var(--soft); }
.fwlist .row { gap: 12px; font-size: 13px; }
.fwlist, .apps, .hist, .ethtab, .usage, .speedlist { flex-shrink: 0; }
.privlist { flex-shrink: 0; }
.privlist .row { gap: 12px; align-items: flex-start; padding-top: 11px; padding-bottom: 11px; }
.privlist .mark { width: 16px; flex: none; text-align: center; color: var(--faint); font-weight: 600; }
.privlist .btn, .privlist .tag { align-self: center; }
.privlist .mark.bad { color: var(--text); }
.privlist .t { font-size: 13px; font-weight: 600; }
.privlist .d { font-size: 12.5px; color: var(--muted); line-height: 1.5; }
.tag.line.strong { border-color: var(--warn); color: var(--warn); }
.copyable { display: flex; align-items: center; gap: 6px; cursor: default; }
.copyable:hover { color: var(--text); }
.mono { font-family: 'Cascadia Mono', Consolas, 'SF Mono', Menlo, 'DejaVu Sans Mono', monospace; font-size: 12.5px; }
.note { margin: 0; font-size: 12.5px; color: var(--faint); }
.cols { display: flex; gap: 14px; }
.cols > div { flex: 1; min-width: 0; }

/* buttons */
.btn { height: 34px; padding: 0 14px; border-radius: 8px; border: 1px solid var(--line); background: var(--raise);
  color: var(--text); font-size: 13.5px; font-weight: 600; line-height: 18px; white-space: nowrap; display: flex; align-items: center; justify-content: center; gap: 8px; flex: none; }
.btn:hover { background: var(--hover); }
.btn.sm { height: 30px; padding: 0 12px; font-size: 13px; }
.btn.ghost { background: transparent; }
.btn.pri { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
.btn.pri:hover { opacity: .9; }
.btn.lg { height: 38px; padding: 0 18px; font-size: 14px; }
.btn.off, .btn.off:hover { opacity: .45; cursor: default; }
.row .btn { height: 30px; padding: 0 12px; font-size: 13px; }
.tag { flex: none; white-space: nowrap; font-size: 12px; font-weight: 600; border-radius: 99px; padding: 2px 9px; background: var(--soft2); }

/* hero band */
.band { display: flex; align-items: center; gap: 14px; padding: 12px 16px; border-radius: 12px; border: 1px solid var(--line); }
.band.soft { background: var(--soft); border-color: transparent; }
.band .grow { flex: 1; min-width: 0; }
.band .t { font-size: 15px; font-weight: 600; }
.band .d { font-size: 13px; color: var(--muted); margin-top: 2px; }

/* stats */
.stats { display: flex; gap: 10px; }
.stat { flex: 1; min-width: 0; background: var(--raise); border: 1px solid var(--line); border-radius: 12px; padding: 12px 14px; }
.stat .k { font-size: 12px; color: var(--muted); }
.stat .v { font-size: 17px; font-weight: 600; margin-top: 3px; white-space: nowrap; overflow: hidden; }
.stat .s { font-size: 12px; color: var(--faint); margin-top: 2px; white-space: nowrap; overflow: hidden; }

/* status marks */
.mark { width: 22px; height: 22px; border-radius: 99px; flex: none; display: flex; align-items: center; justify-content: center; }
.mark.ok { border: 1.5px solid var(--ok); }
.mark.bad { background: var(--bad); color: var(--panel); font-size: 13px; font-weight: 800; }
.mark.skip { border: 1.5px dashed var(--faint); color: var(--faint); }

/* radio, switch */
.radio { width: 18px; height: 18px; border-radius: 99px; border: 1.5px solid var(--faint); flex: none; }
.radio.on { border: 5px solid var(--hl); }
.switch { width: 40px; height: 22px; border-radius: 99px; background: var(--bar); position: relative; flex: none; border: 0; padding: 0; }
.switch.on { background: var(--accent); }
.switch .knob { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 99px; background: var(--panel); }
.switch.on .knob { left: 21px; background: #FFFFFF; }

/* form */
.field { display: flex; flex-direction: column; }
.field .l { margin-bottom: 6px; }
.field .h, .field .e { margin-top: 6px; }
.field .l { font-size: 13px; font-weight: 600; }
.field input, .search input { height: 34px; border: 1px solid var(--line); border-radius: 8px; background: var(--field);
  color: var(--text); padding: 7px 12px; line-height: 18px; font-size: 14px; width: 100%; }
.field.err input { border-color: var(--bad); border-width: 2px; }
.field .h { font-size: 12.5px; color: var(--muted); }
.field .e { font-size: 12.5px; font-weight: 600; }
.formcard { background: var(--raise); border: 1px solid var(--line); border-radius: 12px; padding: 16px; display: flex; flex-direction: column; gap: 14px; }
.formcard.dim { opacity: .5; }
.actions { display: flex; align-items: center; gap: 10px; }
.actions .grow { flex: 1; font-size: 13px; color: var(--muted); }
.search { display: flex; align-items: center; gap: 8px; width: 210px; }

/* pre / output */
pre.out { margin: 0; padding: 12px 14px; border-radius: 8px; background: var(--field); border: 1px solid var(--line);
  color: var(--muted); white-space: pre-wrap; line-height: 1.5; font-size: 12px; overflow-x: hidden; }

/* charts */
.chart { display: flex; gap: 5px; height: 96px; }
.chart .c { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 5px; justify-content: flex-end; }
.chart .b { width: 100%; border-radius: 4px; background: var(--bar); }
.chart .b.best { background: var(--ok); }
.chart .b.you { background: var(--bar-hi); }
.chart .n { font-size: 11px; color: var(--faint); }
.chart .n.hi { color: var(--text); font-weight: 600; }
.legend { display: flex; gap: 16px; font-size: 12px; color: var(--muted); margin-top: 10px; }
.legend span { display: flex; align-items: center; gap: 6px; }
.sw { width: 9px; height: 9px; border-radius: 2px; background: var(--ok); }
.sw.you { background: var(--bar-hi); }
.chips { display: flex; flex-wrap: wrap; gap: 6px; }
.chip { font-size: 12px; padding: 3px 8px; border-radius: 6px; border: 1px solid var(--line); color: var(--muted); }
.chip.best { color: var(--ok); border-color: var(--ok); font-weight: 600; }
.chip.you { border-color: var(--hl); background: var(--soft2); color: var(--text); font-weight: 600; }

/* empty / soon */
.empty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; gap: 8px; padding: 24px; color: var(--muted); }
.empty .t { font-size: 16px; font-weight: 600; color: var(--text); }
.soonlist { display: flex; flex-direction: column; gap: 4px; margin-top: 6px; font-size: 13px; }

/* toast */
.toast { position: absolute; right: 20px; bottom: 20px; display: flex; align-items: center; gap: 12px; padding: 10px 14px 10px 10px;
  border-radius: 10px; background: var(--text); color: var(--panel); font-size: 13.5px; max-width: 460px; }
.toast .i { width: 22px; height: 22px; border-radius: 99px; background: var(--panel); color: var(--text); flex: none;
  display: flex; align-items: center; justify-content: center; font-weight: 800; font-size: 13px; }
.toast a { color: var(--panel); font-weight: 600; }

/* Spacing between blocks. A margin, not `gap`: Blitz gives `if`s that render
   nothing their own flex slot, so a gap would be counted twice there. */
.scroll { position: absolute; border-radius: 99px; background: var(--soft2); }
.scroll .thumb { position: absolute; left: 0; width: 100%; border-radius: 99px; background: var(--bar); }
.scroll .thumb.hot { background: var(--bar-hi); }
.content > * { margin-bottom: 12px; flex-shrink: 0; }
.content > pre.out { margin-bottom: 12px; }
.content > .caprow { margin-bottom: 8px; }

/* locked screen */
.locked { flex: 1; display: flex; align-items: center; justify-content: center; padding: 24px; }
.locked .card { width: 440px; background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 26px; display: flex; flex-direction: column; gap: 10px; align-items: center; text-align: center; }
.locked .t { font-size: 19px; font-weight: 600; }
.locked .d { font-size: 13.5px; color: var(--muted); }
.locked .r { font-size: 12.5px; font-family: 'Cascadia Mono', Consolas, monospace; color: var(--text); }
"#;
