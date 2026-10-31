/// 本地回测界面首页：三 Tab（单次/对比/寻优）+ 结果 iframe（纯静态，无外部依赖）。
pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>xlh 回测</title>
<style>
*,*::before,*::after{box-sizing:border-box;margin:0;padding:0}
body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,Arial,sans-serif;background:#f5f6fa;color:#2c3e50}
.wrap{max-width:1200px;margin:0 auto;padding:20px 16px}
h1{font-size:1.5rem;color:#1a252f;margin-bottom:14px}
.groups{display:flex;gap:8px;margin-bottom:14px}
.group{padding:8px 24px;cursor:pointer;border:1px solid #d0d7e2;background:#fff;border-radius:8px;font-size:1rem;color:#5a6a7a;font-weight:600}
.group.active{background:#c0392b;color:#fff;border-color:#c0392b}
.tabs{display:flex;gap:6px;margin-bottom:14px;border-bottom:2px solid #e0e4ea}
.tab{padding:9px 18px;cursor:pointer;border:none;background:none;font-size:.95rem;color:#7f8c8d;border-bottom:2px solid transparent;margin-bottom:-2px}
.tab.active{color:#c0392b;border-bottom-color:#c0392b;font-weight:600}
.panel{display:none}
.panel.active{display:block}
.card{background:#fff;border:1px solid #e0e4ea;border-radius:10px;padding:18px;margin-bottom:16px;box-shadow:0 1px 4px rgba(0,0,0,.06)}
.row{display:flex;flex-wrap:wrap;gap:12px 18px;align-items:flex-end}
.field{display:flex;flex-direction:column;gap:4px}
.field label{font-size:.8rem;color:#5a6a7a}
.field input,.field select,.field textarea{padding:7px 9px;border:1px solid #cfd6e0;border-radius:6px;font-size:.9rem}
.field input[type=number]{width:120px}
button.run{padding:9px 22px;background:#c0392b;color:#fff;border:none;border-radius:6px;font-size:.95rem;cursor:pointer;margin-top:12px}
button.run:disabled{opacity:.5;cursor:wait}
.params.hidden{display:none}
.crow{border:1px solid #eaecef;border-radius:8px;padding:12px;margin-bottom:10px;background:#fafbfc}
.crow .row{align-items:flex-end}
button.small{padding:5px 12px;border:1px solid #cfd6e0;background:#fff;border-radius:6px;cursor:pointer;font-size:.85rem}
button.del{color:#c0392b;border-color:#e8b9b3}
#result{width:100%;height:1400px;border:1px solid #e0e4ea;border-radius:10px;background:#fff;margin-top:8px}
.hint{color:#7f8c8d;font-size:.85rem;margin-top:8px}
.combo{position:relative}
.fund-dropdown{position:absolute;left:0;top:100%;z-index:20;min-width:240px;background:#fff;border:1px solid #cfd6e0;border-radius:6px;max-height:260px;overflow:auto;box-shadow:0 4px 12px rgba(0,0,0,.1);display:none}
.fund-dropdown.show{display:block}
.fund-item{padding:6px 10px;cursor:pointer;font-size:.88rem;white-space:nowrap}
.fund-item:hover,.fund-item.active{background:#f0f2f5}
.fund-item .code{color:#c0392b;font-weight:600;margin-right:8px}
</style>
</head>
<body>
<div id="xlh-bar" style="position:sticky;top:0;z-index:50;display:flex;gap:12px;align-items:center;padding:8px 14px;font:13px system-ui;background:#111827;color:#e5e7eb;border-bottom:1px solid #374151">
  <span id="xlh-user"></span>
  <span id="xlh-status"></span>
  <span style="flex:1"></span>
  <input id="xlh-code" placeholder="授权码" style="padding:4px 8px;border-radius:6px;border:1px solid #374151;background:#0b1220;color:#e5e7eb">
  <button onclick="xlhActivate()" style="padding:4px 10px;border:0;border-radius:6px;background:#3b82f6;color:#fff;cursor:pointer">激活/续期</button>
  <a href="/trade" style="color:#fca5a5">交易</a>
  <a id="xlh-admin" href="/admin" style="display:none;color:#93c5fd">管理后台</a>
  <button onclick="xlhPwOpen()" style="padding:4px 10px;border:0;border-radius:6px;background:#374151;color:#fff;cursor:pointer">修改密码</button>
  <button onclick="xlhLogout()" style="padding:4px 10px;border:0;border-radius:6px;background:#374151;color:#fff;cursor:pointer">退出</button>
  <a href="/help" target="_blank" style="padding:4px 10px;border-radius:6px;background:#065f46;color:#fff;text-decoration:none">使用帮助</a>
</div>
<div id="xlh-pw-mask" style="display:none;position:fixed;inset:0;z-index:100;background:rgba(0,0,0,.5);align-items:center;justify-content:center">
  <div style="background:#111827;color:#e5e7eb;border:1px solid #374151;border-radius:10px;padding:18px;width:300px;font:13px system-ui">
    <div style="font-size:15px;margin-bottom:12px">修改密码</div>
    <input id="pw-old" type="password" placeholder="旧密码" style="width:100%;box-sizing:border-box;margin-bottom:8px;padding:6px 8px;border-radius:6px;border:1px solid #374151;background:#0b1220;color:#e5e7eb">
    <input id="pw-new" type="password" placeholder="新密码（至少6位）" style="width:100%;box-sizing:border-box;margin-bottom:8px;padding:6px 8px;border-radius:6px;border:1px solid #374151;background:#0b1220;color:#e5e7eb">
    <input id="pw-new2" type="password" placeholder="确认新密码" style="width:100%;box-sizing:border-box;margin-bottom:12px;padding:6px 8px;border-radius:6px;border:1px solid #374151;background:#0b1220;color:#e5e7eb">
    <div style="text-align:right">
      <button onclick="xlhPwClose()" style="padding:5px 12px;border:0;border-radius:6px;background:#374151;color:#fff;cursor:pointer;margin-right:6px">取消</button>
      <button onclick="xlhPwSubmit()" style="padding:5px 12px;border:0;border-radius:6px;background:#3b82f6;color:#fff;cursor:pointer">提交</button>
    </div>
  </div>
</div>
<script>
async function xlhMe(){
  const r=await fetch('/api/auth/me'); if(!r.ok){location.href='/login';return;}
  const j=await r.json();
  document.getElementById('xlh-user').textContent='👤 '+j.username;
  const color={active:'#4ade80',warning:'#facc15',grace:'#f87171',inactive:'#f87171',expired:'#f87171'}[j.status]||'#e5e7eb';
  const text={active:'授权正常 · 到期 '+j.expires_at,warning:'⚠ '+j.remaining_days+' 天后到期，请续期',grace:'⚠ 已到期，宽限期内（尽快续期）',inactive:'未激活，请输入授权码',expired:'已过期，请续期'}[j.status]||j.status;
  const s=document.getElementById('xlh-status'); s.textContent=text; s.style.color=color;
  document.getElementById('xlh-admin').style.display=j.is_admin?'inline':'none';
}
async function xlhActivate(){
  const code=document.getElementById('xlh-code').value.trim();
  if(!code){alert('请输入授权码');return;}
  try{
    const r=await fetch('/api/auth/activate',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({code})});
    const j=await r.json().catch(()=>({}));
    if(r.ok){alert('激活成功，到期日 '+j.expires_at);location.reload();}
    else{alert(({code_not_found:'授权码不存在',code_used:'授权码已被使用',code_revoked:'授权码已作废'})[j.error]||('激活失败: '+(j.error||r.status)));}
  }catch(e){alert('激活请求失败：'+((e&&e.message)||e));}
}
async function xlhLogout(){await fetch('/api/auth/logout',{method:'POST'});location.href='/login';}
function xlhPwOpen(){document.getElementById('pw-old').value='';document.getElementById('pw-new').value='';document.getElementById('pw-new2').value='';document.getElementById('xlh-pw-mask').style.display='flex';}
function xlhPwClose(){document.getElementById('xlh-pw-mask').style.display='none';}
async function xlhPwSubmit(){
  const cur=document.getElementById('pw-old').value,nw=document.getElementById('pw-new').value,nw2=document.getElementById('pw-new2').value;
  if(nw.length<6){alert('新密码至少 6 位');return;}
  if(nw!==nw2){alert('两次新密码不一致');return;}
  try{
    const r=await fetch('/api/auth/change_password',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({current_password:cur,new_password:nw})});
    const j=await r.json().catch(()=>({}));
    if(r.ok){alert('密码已修改');xlhPwClose();}
    else{alert(({wrong_password:'旧密码错误',invalid_password:'新密码至少 6 位'})[j.error]||('修改失败: '+(j.error||r.status)));}
  }catch(e){alert('请求失败：'+((e&&e.message)||e));}
}
// 核心请求 403 时提示激活
const _f=window.fetch; window.fetch=async(...a)=>{const r=await _f(...a);if(r.status===403){const c=r.clone();const j=await c.json().catch(()=>({}));if(j.error==='license_required'||j.error==='expired'){document.getElementById('xlh-code').focus();}}return r;};
xlhMe();
</script>
<div class="wrap">
  <h1>xlh 回测</h1>
  <div class="groups">
    <button class="group active" data-group="fund">基金</button>
    <button class="group" data-group="stock">股票</button>
    <button class="group" data-group="ai">AI 分析</button>
  </div>
  <div class="card" id="sync-card">
    <div class="row" style="align-items:flex-end">
      <strong style="margin-right:8px">数据同步</strong>
      <button class="small" id="sync-all">同步全部已缓存</button>
      <div class="field combo"><label>基金代码</label><input id="sync-code" placeholder="如 161725"/></div>
      <button class="small" id="sync-one">同步此基金</button>
    </div>
    <div id="sync-result" class="hint" style="margin-top:8px"></div>
  </div>
  <div class="card" id="s-sync-card" style="display:none">
    <div class="row" style="align-items:flex-end">
      <strong style="margin-right:8px">数据同步</strong>
      <button class="small" id="s-sync-all">同步全部已缓存</button>
      <div class="field combo"><label>股票代码</label><input id="s-sync-code" placeholder="如 600519 / 00700 / AAPL"/></div>
      <button class="small" id="s-sync-one">同步此股票</button>
    </div>
    <div id="s-sync-result" class="hint" style="margin-top:8px"></div>
  </div>
  <div class="tabs" id="tabs-fund">
    <button class="tab active" data-tab="single">单次</button>
    <button class="tab" data-tab="compare">对比</button>
    <button class="tab" data-tab="optimize">寻优</button>
    <button class="tab" data-tab="diagnose">诊断</button>
    <button class="tab" data-tab="recommend">推荐</button>
    <button class="tab" data-tab="holdings">持仓概览</button>
    <button class="tab" data-tab="push">推送</button>
  </div>
  <div class="tabs" id="tabs-stock" style="display:none">
    <button class="tab" data-tab="s-diagnose">股诊断</button>
    <button class="tab" data-tab="s-backtest">股回测</button>
    <button class="tab" data-tab="s-screen">股选股</button>
    <button class="tab" data-tab="s-quality">质量筛选</button>
    <button class="tab" data-tab="s-attrib">归因分解</button>
    <button class="tab" data-tab="s-realtime">盘中异动</button>
  </div>

  <!-- 单次 -->
  <div class="panel active" id="panel-single">
    <div class="card">
      <form id="f-single" class="row">
        <div class="field"><label>基金代码</label><input name="fund_code" value="161725"/></div>
        <div class="field"><label>起始日</label><input type="date" name="start" value="2020-01-01"/></div>
        <div class="field"><label>结束日</label><input type="date" name="end" value="2024-12-31"/></div>
        <div class="field"><label>策略</label>
          <select name="strategy" class="strat">
            <option value="dca">普通定投</option>
            <option value="smart_dca" selected>智能定投</option>
            <option value="trend">均线择时</option>
            <option value="rsi">RSI超买超卖</option>
            <option value="adaptive">自适应</option>
          </select>
        </div>
        <span class="params" data-for="dca smart_dca adaptive" style="display:contents">
          <div class="field"><label>周期</label><select name="period"><option value="monthly">月</option><option value="weekly">周</option></select></div>
          <div class="field"><label>定投日</label><input type="number" name="day" value="1"/></div>
          <div class="field"><label>每期金额</label><input type="number" name="base_amount" value="1000"/></div>
        </span>
        <span class="params" data-for="smart_dca" style="display:contents">
          <div class="field"><label>均线窗口</label><input type="number" name="ma_window" value="250"/></div>
          <div class="field"><label>k 系数</label><input type="number" step="0.1" name="k" value="1.0"/></div>
        </span>
        <span class="params" data-for="trend" style="display:contents">
          <div class="field"><label>短窗口</label><input type="number" name="short_window" value="20"/></div>
          <div class="field"><label>长窗口</label><input type="number" name="long_window" value="60"/></div>
          <div class="field"><label>每次金额</label><input type="number" name="amount" value="1000"/></div>
        </span>
        <span class="params" data-for="rsi" style="display:contents">
          <div class="field"><label>RSI周期</label><input type="number" name="rsi_window" value="14"/></div>
          <div class="field"><label>超卖线</label><input type="number" name="oversold" value="30"/></div>
          <div class="field"><label>超买线</label><input type="number" name="overbought" value="70"/></div>
          <div class="field"><label>每次金额</label><input type="number" name="amount" value="1000"/></div>
        </span>
        <div class="field"><label>买入费率</label><input type="number" step="0.0001" name="buy_rate" value="0.0015"/></div>
        <div class="field"><label>初始现金</label><input type="number" name="initial_cash" value="0"/></div>
      </form>
      <button class="run" id="run-single">运行</button>
    </div>
  </div>

  <!-- 对比 -->
  <div class="panel" id="panel-compare">
    <div class="card">
      <div class="row">
        <div class="field"><label>默认基金代码</label><input id="cmp-fund" value="161725"/></div>
        <div class="field"><label>起始日</label><input type="date" id="cmp-start" value="2020-01-01"/></div>
        <div class="field"><label>结束日</label><input type="date" id="cmp-end" value="2024-12-31"/></div>
        <div class="field"><label>买入费率</label><input type="number" step="0.0001" id="cmp-buy" value="0.0015"/></div>
        <div class="field"><label>初始现金</label><input type="number" id="cmp-cash" value="0"/></div>
      </div>
      <div id="compare-rows" style="margin-top:14px"></div>
      <button class="small" id="add-row">+ 添加策略</button>
      <button class="run" id="run-compare">运行对比</button>
      <div class="hint">每行一个命名策略；基金代码留空则用默认基金。</div>
    </div>
  </div>

  <!-- 寻优 -->
  <div class="panel" id="panel-optimize">
    <div class="card">
      <div class="row">
        <div class="field"><label>基金代码</label><input id="opt-fund" value="161725"/></div>
        <div class="field"><label>起始日</label><input type="date" id="opt-start" value="2020-01-01"/></div>
        <div class="field"><label>结束日</label><input type="date" id="opt-end" value="2024-12-31"/></div>
        <div class="field"><label>策略</label>
          <select id="opt-strat" class="strat-opt">
            <option value="dca">普通定投</option>
            <option value="smart_dca" selected>智能定投</option>
            <option value="trend">均线择时</option>
            <option value="rsi">RSI超买超卖</option>
            <option value="adaptive">自适应</option>
          </select>
        </div>
        <div class="field"><label>排序指标</label>
          <select id="opt-metric">
            <option value="sharpe" selected>夏普</option>
            <option value="total_return">总收益</option>
            <option value="annualized">年化</option>
            <option value="max_drawdown">最大回撤</option>
          </select>
        </div>
        <div class="field"><label>Top-N</label><input type="number" id="opt-topn" value="5"/></div>
        <div class="field"><label>买入费率</label><input type="number" step="0.0001" id="opt-buy" value="0.0015"/></div>
        <div class="field"><label>初始现金</label><input type="number" id="opt-cash" value="0"/></div>
      </div>
      <div class="row" id="opt-grid" style="margin-top:14px"></div>
      <button class="run" id="run-optimize">运行寻优</button>
      <div class="hint">参数填逗号分隔的多个候选值，如 均线窗口 = 120,250,500。取笛卡尔积。</div>
      <div class="hint" style="margin-top:6px;background:#fffbf0;border-left:4px solid #b8860b;padding:8px 10px;color:#5a4a1a">
        <strong>⚠ 关于「最优参数」</strong>：参数在<strong>训练段</strong>（前 70%）上从所有组合里选出，
        绩效在<strong>检验段</strong>（后 30%，选参数时未见过）上实测 —— 报告里两组数字并排给出，
        <strong>请只看检验段</strong>。训练段的数字是从 N 个组合里 argmax 出来的最大值，必然好看，
        它是选择偏差的上界，不代表任何预期收益。组合搜得越多，训练段的「最优」越可能只是噪声。
      </div>
    </div>
  </div>

  <!-- 诊断 -->
  <div class="panel" id="panel-diagnose">
    <div class="card">
      <div class="row">
        <div class="field combo"><label>基金代码</label><input id="diag-fund" value="161725"/></div>
        <div class="field"><label>窗口(交易日)</label><input type="number" id="diag-window" value="120"/></div>
        <div class="field"><label>波动带窗口</label><input type="number" id="diag-band" value="60"/></div>
        <div class="field"><label>买入基准(元)</label><input type="number" id="diag-base" value="1000"/></div>
        <div class="field"><label>卖出基准(%)</label><input type="number" id="diag-sell" value="20"/></div>
        <button class="run" id="run-diagnose">诊断</button>
      </div>
      <div id="diag-result" style="margin-top:14px"></div>
      <div class="hint" style="margin-top:10px">说明：基于历史净值的统计描述与启发式规则，不预测未来走势，不构成任何投资建议。</div>
    </div>
  </div>

  <!-- 推荐 -->
  <div class="panel" id="panel-recommend">
    <div class="card">
      <details open style="margin-bottom:12px">
        <summary style="cursor:pointer;font-weight:600;color:#1a252f">算法说明（点击展开/收起）</summary>
        <div style="margin-top:10px;color:#34495e;font-size:.9rem;line-height:1.7">
          <div>1) <strong>综合评分</strong>：score = 0.4·z(收益) + 0.4·z(夏普) − 0.2·z(最大回撤)，对池内各基金做标准化（z 分数），回撤为负向。</div>
          <div>2) <strong>样本外验证</strong>：历史按 70/30 切分；训练段（前 70%）从 5 个策略里按综合评分选最优，检验段（后 30%）实测该策略表现。</div>
          <div style="color:#b8860b">2b) <strong>⚠ 这里有一个已知偏差，别被 Top5 的数字骗了</strong>：Top5 的<strong>排名</strong>用的就是检验段指标，而展示给你的"样本外收益/夏普"<strong>正是同一批被用来排序的数字</strong>。在检验集上挑赢家、又把检验集的成绩当作无偏估计报出来，这叫 winner's curse —— Top5 的样本外数字会<strong>系统性偏高</strong>。真正无偏需要第三段数据（挑选段 / 检验段分离），本项目尚未实现。</div>
          <div style="color:#b8860b">2c) <strong>⚠ 池子是人工挑的</strong>：预设池注明含"口碑主动"基金 —— 这是<strong>用今天的声誉去挑基金、再回测它们过去 8 年</strong>。今天有口碑的基金过去当然表现好，这是后视选择偏差，会让所有策略的历史绩效凭空变好。清盘/合并的基金取不到数据，也不在池中。</div>
          <div>3) <strong>候选策略（固定参数）</strong>：普通定投 / 智能定投(MA250) / 均线择时(20·60) / RSI(14·30·70) / 自适应。</div>
          <div>4) <strong>当前择时</strong>：用近段净值的均线 ±σ 波动带——低吸线≈中轴−σ、高抛线≈中轴+σ，结合形态（上涨红 / 下跌绿 / 震荡灰）给出当下信号。</div>
          <div style="color:#c0392b;margin-top:6px">5) 免责声明：基于历史净值的统计回测与启发式规则，不预测未来走势，不构成任何投资建议。</div>
        </div>
      </details>
      <div class="row">
        <div class="field"><label>取 Top-N</label><input type="number" id="rec-topn" value="5"/></div>
        <button class="run" id="run-recommend">生成推荐</button>
      </div>
      <div class="hint" style="margin-top:8px">首次需联网抓取精选池全部基金净值（数十只，约几十秒）；命中缓存后秒级。</div>
      <div id="rec-result" style="margin-top:14px"></div>
    </div>
  </div>

  <!-- 持仓概览 -->
  <div class="panel" id="panel-holdings">
    <div class="card">
      <div class="row">
        <div class="field"><label>总持仓金额(元)</label><input type="number" id="hd-total" placeholder="选填"/></div>
        <div class="field"><label>持有收益(元)</label><input type="number" id="hd-profit" placeholder="选填"/></div>
        <div class="field"><label>累计收益(元)</label><input type="number" id="hd-cum" placeholder="选填"/></div>
      </div>
      <div id="hd-rows" style="margin-top:14px"></div>
      <button class="small" id="hd-add">+ 添加持仓</button>
      <button class="run" id="run-holdings">生成概览</button>
      <div class="hint" style="margin-top:8px">按你的实际持仓，逐只做多策略样本外评估，并给出组合层面的风险提示。<strong>不给择时下单金额</strong> —— 原先的「加仓 X 元」由 ±σ 波动带驱动，而该信号经前瞻检验跑不赢「随便哪天买」（见下方说明）。唯一会给出的金额是「集中度减仓」，那是风险规则、不预测涨跌。首次联网抓取净值较慢，命中缓存后秒级。</div>
      <div id="hd-result" style="margin-top:14px"></div>
      <div id="hd-save-wrap" style="margin-top:10px;display:none">
        <button class="small" id="hd-save">保存到历史</button>
        <span id="hd-save-msg" style="margin-left:10px;color:#27ae60"></span>
      </div>
      <div style="margin-top:18px;border-top:1px solid #eee;padding-top:12px">
        <button class="small" id="hd-hist-load">查看历史建议</button>
        <div id="hd-hist" style="margin-top:10px"></div>
      </div>
    </div>
  </div>

  <!-- 推送 -->
  <div class="panel" id="panel-push">
    <!-- 推送为什么不触发。守护是独立进程（可选容器），没启动时配置能存、能提示「已保存」，
         但永远不会推 —— 而用户只会以为是 cron 不生效。这里把它挑明。 -->
    <div id="pu-status" style="margin-bottom:12px"></div>
    <div class="card">
      <div class="row">
        <div class="field"><label>渠道</label>
          <select id="pu-kind">
            <option value="feishu">飞书</option>
            <option value="dingtalk">钉钉</option>
            <option value="wework">企业微信</option>
            <option value="serverchan">Server酱(微信)</option>
          </select>
        </div>
        <div class="field" style="flex:1;min-width:280px"><label>webhook / sendkey</label><input id="pu-webhook" placeholder="群机器人地址；Server酱填 sendkey"/></div>
        <div class="field"><label>加签密钥(可选)</label><input id="pu-secret" placeholder="钉钉/飞书 secret"/></div>
        <div class="field"><label>飞书关键词(可选)</label><input id="pu-keyword" placeholder="飞书机器人安全设置中的关键词"/></div>
        <div class="field"><label>cron(6段含秒)</label><input id="pu-cron" value="0 30 8 * * *"/></div>
        <div class="field"><label>仅有新数据时推</label><select id="pu-onlynew"><option value="true">是</option><option value="false">否</option></select></div>
      </div>
      <div class="row" style="margin-top:10px">
        <div class="field"><label>总持仓金额</label><input type="number" id="pu-total" placeholder="选填"/></div>
        <div class="field"><label>持有收益</label><input type="number" id="pu-profit" placeholder="选填"/></div>
        <div class="field"><label>累计收益</label><input type="number" id="pu-cum" placeholder="选填"/></div>
      </div>

      <div style="margin-top:14px;font-weight:600;color:#1a252f">基金持仓</div>
      <div id="pu-fund-rows"></div>
      <button class="small" id="pu-add-fund">+ 基金</button>

      <div style="margin-top:14px;font-weight:600;color:#1a252f">股票持仓</div>
      <div id="pu-stock-rows"></div>
      <button class="small" id="pu-add-stock">+ 股票</button>

      <div class="row" style="margin-top:14px">
        <div class="field" style="flex:1;min-width:240px"><label>额外诊断·基金(逗号分隔)</label><input id="pu-diag-fund" placeholder="如 110022,161725"/></div>
        <div class="field" style="flex:1;min-width:240px"><label>额外诊断·股票(逗号分隔)</label><input id="pu-diag-stock" placeholder="如 600519,000001"/></div>
      </div>
      <div class="row" style="margin-top:10px">
        <div class="field" style="flex:1;min-width:360px"><label>盘中异动·自选股票监控（逗号分隔）</label><input id="pu-rt-watch" placeholder="如 600519,300750；仅 A 股，触发明确买卖信号才推送"/></div>
      </div>

      <div style="margin-top:14px;font-weight:600;color:#1a252f">质量筛选（可选）</div>
      <div class="row">
        <div class="field" style="flex:1;min-width:240px"><label>待筛股票(逗号分隔，留空=不推送该章节)</label><input id="pu-screen-codes" placeholder="如 600519,300750,600036"/></div>
        <div class="field"><label>取 Top-N</label><input type="number" id="pu-screen-topn" value="10"/></div>
      </div>
      <div class="hint">推送里会多出「质量筛选（排除法，非推荐）」一节：只列排除结果与可核验事实，并强制附带历史基础发生率。</div>

      <div style="margin-top:14px">
        <button class="small" id="pu-load">读取当前配置</button>
        <button class="small" id="pu-save">保存</button>
        <button class="small" id="pu-preview">预览消息</button>
        <button class="run" id="pu-test">立即推送</button>
      </div>
      <div id="pu-msg" class="hint" style="margin-top:8px"></div>
      <pre id="pu-preview-box" style="margin-top:10px;white-space:pre-wrap;background:#fafbfc;border:1px solid #eaecef;border-radius:8px;padding:12px;display:none"></pre>
      <div class="hint" style="margin-top:8px">保存写入数据库 <code>data/xlh.db</code>（按用户隔离）；<code>push.toml</code> 只是首次启动时的一次性导入，已不再是存储位置。后台 <code>xlh push</code> 守护进程每分钟重读配置，<strong>无需重启</strong>。secret 原样读写。</div>
    </div>
  </div>

  <!-- 股诊断 -->
  <div class="panel" id="panel-s-diagnose">
    <div class="card">
      <div class="row">
        <div class="field"><label>市场</label><select id="sd-market"><option value="cn">沪深</option><option value="us">美股</option><option value="hk">港股</option></select></div>
        <div class="field combo"><label>股票代码</label><input id="sd-code" placeholder="如 600519 / 000001"/></div>
        <button class="run" id="run-s-diagnose">诊断</button>
      </div>
      <div class="row" style="margin-top:10px;gap:8px;flex-wrap:wrap" id="stock-shortcuts"></div>
      <div class="hint" id="sd-market-note" style="margin-top:8px"></div>
      <div id="sd-result" style="margin-top:14px"></div>
      <div class="hint" style="margin-top:10px">支持 A 股、港股、美股；美股可输入 AAPL、NVDA 或 us.TSLA。提供日线趋势、MA/MACD/布林/RSI、方向模型和历史信号检验；复权情况以结果说明为准。</div>
    </div>
  </div>

  <!-- 股回测 -->
  <div class="panel" id="panel-s-backtest">
    <div class="card">
      <div class="row">
        <div class="field"><label>市场</label><select id="sb-market"><option value="cn">沪深</option><option value="us">美股</option><option value="hk">港股</option></select></div>
        <div class="field combo"><label>股票代码</label><input id="sb-code" placeholder="如 600519 / 000001"/></div>
        <div class="field"><label>起始日</label><input type="date" id="sb-start" value="2020-01-01"/></div>
        <div class="field"><label>结束日</label><input type="date" id="sb-end" value="2024-12-31"/></div>
        <div class="field"><label>策略</label>
          <select id="sb-strat">
            <option value="dca">普通定投</option>
            <option value="smart_dca" selected>智能定投</option>
            <option value="trend">均线择时</option>
            <option value="rsi">RSI超买超卖</option>
            <option value="adaptive">自适应</option>
          </select>
        </div>
        <div class="field"><label>初始现金</label><input type="number" id="sb-cash" value="0"/></div>
      </div>
      <div class="row" id="sb-params" style="margin-top:12px"></div>
      <button class="run" id="run-s-backtest">回测</button>
      <div id="sb-result" style="margin-top:14px"></div>
      <div class="hint" style="margin-top:8px">费率按市场自动选择（A股/港股/美股）；撮合走后复权价。不构成任何投资建议。</div>
    </div>
  </div>

  <!-- 股选股 -->
  <div class="panel" id="panel-s-screen">
    <div class="card">
      <div class="row">
        <div class="field"><label>取 Top-N</label><input type="number" id="ss-topn" value="5"/></div>
        <button class="run" id="run-s-screen">选股</button>
      </div>
      <div class="hint" style="margin-top:8px">对预设股票池逐只多策略样本外评分 + 技术诊断后排名；首次联网抓取较慢，命中缓存后秒级。不构成任何投资建议。</div>
      <div id="ss-result" style="margin-top:14px"></div>
    </div>
  </div>

  <!-- 盘中异动（守护抓取，此处只读库）-->
  <div class="panel" id="panel-s-realtime">
    <div class="card">
      <div class="row" style="margin-bottom:10px">
        <div class="field" style="flex:1;min-width:320px"><label>自选股票监控（逗号分隔，仅 A 股）</label><input id="rt-watch-codes" placeholder="如 600519,300750"/></div>
        <button class="small" id="rt-watch-save">保存监控</button>
      </div>
      <div id="rt-watch-status" class="hint" style="margin-bottom:10px">未设置自选监控；全市场异动仍会展示。</div>
      <div class="row">
        <div class="field"><label>日期</label><input type="date" id="rt-day"/></div>
        <button class="run" id="run-s-realtime">查看</button>
      </div>
      <div class="hint" style="margin-top:8px">
        <strong>这是线索，不是策略。</strong>开市日 10:00–11:30、13:30–15:00 每 10 分钟抓一次全 A 股快照，
        「价格突变 + 量能放大」双阈值触发。<strong>阈值是拍脑袋定的，未经前瞻检验</strong> ——
        本项目基金侧同款择时逻辑上线后被证伪、已删除。每条信号连同其收盘结局永久留档，
        正是为了几个月后能用真实数据回答「这套阈值到底有没有用」。在那之前，别拿它当交易依据。<br/>
        「主力资金」是东财按单笔成交金额<strong>分档推算</strong>的代理指标，非真实席位数据，
        分不出机构/游资/拆单，也识别不了对倒。
      </div>
      <div id="rt-result" style="margin-top:14px"></div>
    </div>
  </div>

  <!-- 质量筛选（排除法，非推荐）-->
  <div class="panel" id="panel-s-quality">
    <div class="card">
      <div class="row">
        <div class="field" style="flex:1;min-width:280px"><label>股票代码(逗号分隔，留空用预设池)</label><input id="sq-codes" placeholder="如 600519,300750,600036"/></div>
        <div class="field"><label>取 Top-N</label><input type="number" id="sq-topn" value="20"/></div>
        <button class="run" id="run-s-quality">筛选</button>
      </div>
      <div class="hint" style="margin-top:8px">
        <strong>这不是选股推荐器。</strong>它只做「排除」（近四季度亏损 / ST退市PT壳股 / 财报历史过短 / 市值过小），
        不给评分、不给买卖信号 —— 因为「百倍股事前特征」那类量化阈值经不起检验（详见下方基础发生率）。
        筛选的价值在于挡住明确的坏标的，而不是挑出未来的赢家。首次联网抓财报较慢，命中缓存后秒级。
      </div>
      <div id="sq-result" style="margin-top:14px"></div>
    </div>
  </div>

  <!-- 归因分解 -->
  <div class="panel" id="panel-s-attrib">
    <div class="card">
      <div class="row">
        <div class="field" style="flex:1;min-width:220px"><label>股票代码(仅沪深A股)</label><input id="sa-code" placeholder="如 600519"/></div>
        <div class="field"><label>起始日(选填)</label><input type="date" id="sa-start"/></div>
        <button class="run" id="run-s-attrib">分解</button>
      </div>
      <div class="hint" style="margin-top:8px">
        把「涨了多少倍」拆成 <strong>盈利增长 × 估值扩张 × 分红再投资</strong>。
        同样是上涨，靠盈利增长和靠估值修复是两回事 —— 不拆开看不出来。
        起始日留空则用数据覆盖的最早日期；归因窗口受行情源的后复权覆盖范围限制。
      </div>
      <div id="sa-result" style="margin-top:14px"></div>
    </div>
  </div>

  <div class="panel" id="panel-ai">
    <div class="card">
      <div style="font-weight:600;color:#1a252f;margin-bottom:10px">模型配置（默认 DeepSeek，兼容 OpenAI 格式）</div>
      <div class="row">
        <div class="field"><label>启用 AI 分析</label><select id="ai-enabled"><option value="false">否</option><option value="true">是</option></select></div>
        <div class="field" style="flex:1;min-width:300px"><label>接口地址（HTTPS）</label><input id="ai-base-url" placeholder="https://api.deepseek.com"/></div>
        <div class="field"><label>模型</label><input id="ai-model" placeholder="deepseek-v4-flash"/></div>
        <div class="field" style="flex:1;min-width:250px"><label>API Key</label><input id="ai-key" type="password" placeholder="仅保存在当前用户配置中"/></div>
      </div>
      <div class="row" style="margin-top:10px"><div class="field" style="flex:1"><label>系统提示词（可选）</label><input id="ai-prompt" placeholder="留空使用内置的谨慎分析提示词"/></div><button class="small" id="ai-load">读取配置</button><button class="small" id="ai-save">保存配置</button></div>
      <div id="ai-config-msg" class="hint" style="margin-top:8px">未启用或未配置密钥时不会发出 AI 请求。</div>
    </div>
    <div class="card">
      <div style="font-weight:600;color:#1a252f;margin-bottom:8px">提示词优化</div>
      <div class="field"><label>输入你希望模型关注的内容、输出格式或限制条件</label><textarea id="ai-prompt-draft" rows="7">请按以下五步分析 A 股股票：
1. 初步筛选：通过价值与质量因子寻找具备研究潜力的股票，说明财务健康度、盈利趋势与估值依据。
2. 确认基本盘：深度分析选中股票或指定代码的经营质量、现金流走向与核心竞争力。
3. 资金动向：分析近一个月资金流向、量比和换手率，判断其是否处于相对健康区间。
4. 未来发展：评估所处行业的成长空间、公司发展方向及相关政策支持。
5. 规避风险：综合列出可能导致股价波动的因素、反证与需要继续验证的数据。</textarea></div>
      <div style="margin-top:10px"><button class="small" id="ai-optimize-prompt">用 DeepSeek 优化</button><button class="small" id="ai-use-prompt" disabled>应用到系统提示词</button></div>
      <pre id="ai-prompt-result" style="display:none;margin-top:10px;white-space:pre-wrap;background:#fafbfc;border:1px solid #eaecef;border-radius:8px;padding:12px"></pre>
    </div>
    <div class="card">
      <div class="row">
        <div class="field"><label>品种</label><select id="ai-asset"><option value="stock">股票</option><option value="fund">基金</option></select></div>
        <div class="field"><label>代码</label><input id="ai-code" placeholder="股票 600519 / 基金 110022"/></div>
        <button class="run" id="ai-run">生成分析</button>
      </div>
      <div class="hint" style="margin-top:8px">分析会先由本地生成股票诊断或基金市场状态，再将该数据提交给你配置的模型；内容仅供研究，不构成投资建议。</div>
      <div id="ai-result" style="margin-top:14px;white-space:pre-wrap;line-height:1.65"></div>
      <div style="margin-top:10px"><button class="small" id="ai-ticket-btn" style="display:none">按此分析生成工单</button></div>
    </div>
  </div>

  <iframe id="result" title="回测报告"></iframe>
</div>

<div id="ticket-modal" style="display:none;position:fixed;inset:0;z-index:100;background:rgba(0,0,0,.5);align-items:center;justify-content:center">
  <div class="card" style="width:420px;max-width:92vw;max-height:88vh;overflow:auto;margin-bottom:0">
    <div style="font-size:1.1rem;font-weight:700;color:#1a252f;margin-bottom:12px">生成工单</div>
    <div class="row">
      <div class="field" style="flex:1"><label>代码</label><input id="tk-code" readonly style="background:#f5f6fa;color:#5a6a7a"/></div>
      <div class="field" style="flex:1"><label>名称</label><input id="tk-name" readonly style="background:#f5f6fa;color:#5a6a7a"/></div>
    </div>
    <div class="field" style="margin-top:10px">
      <label>方向</label>
      <div>
        <label style="margin-right:14px;font-weight:400"><input type="radio" name="tk-side" id="tk-side-buy" value="buy" checked/> 买入</label>
        <label style="font-weight:400"><input type="radio" name="tk-side" id="tk-side-sell" value="sell"/> 卖出</label>
      </div>
    </div>
    <div class="field" id="tk-amount-field" style="margin-top:10px">
      <label>买入金额（元，留空 = 按风控单笔上限）</label>
      <input id="tk-amount" type="number" min="0" step="0.01" placeholder="留空按风控单笔上限"/>
    </div>
    <div class="field" id="tk-qty-field" style="margin-top:10px;display:none">
      <label>卖出股数（留空 = 全部可卖）</label>
      <input id="tk-qty" type="number" min="1" step="1" placeholder="留空全部可卖"/>
    </div>
    <div class="field" style="margin-top:10px">
      <label>理由（必填）</label>
      <textarea id="tk-reason" rows="3" maxlength="500" placeholder="下单理由，最多 500 字"></textarea>
    </div>
    <div id="tk-ainote-wrap" style="margin-top:10px;display:none">
      <div id="tk-ainote-toggle" style="cursor:pointer;color:#2980b9;font-size:.85rem">展开 AI 说明 ▾</div>
      <pre id="tk-ainote" style="display:none;margin-top:6px;white-space:pre-wrap;background:#fafbfc;border:1px solid #eaecef;border-radius:8px;padding:10px;font-size:.85rem;max-height:200px;overflow:auto"></pre>
    </div>
    <div id="tk-msg" class="hint" style="margin-top:10px"></div>
    <div style="text-align:right;margin-top:14px">
      <button class="small" id="tk-cancel">取消</button>
      <button class="run" id="tk-submit" style="margin-top:0;margin-left:8px">提交</button>
    </div>
  </div>
</div>

<script>
// 结束日默认今日（本地日期），各 Tab 一致
(function(){
  var t = new Date();
  var iso = t.getFullYear() + '-' + String(t.getMonth()+1).padStart(2,'0') + '-' + String(t.getDate()).padStart(2,'0');
  ['#f-single [name="end"]', '#cmp-end', '#opt-end'].forEach(function(sel){
    var el = document.querySelector(sel);
    if(el) el.value = iso;
  });
})();
var FUNDS = [];
function esc(s){ return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;'); }
fetch('/api/funds').then(function(r){return r.json();})
  .then(function(d){ FUNDS = Array.isArray(d) ? d : []; })
  .catch(function(){ FUNDS = []; });

// 把一个 input 升级为可搜索 combobox（FUNDS 为空时等同普通输入框）
function attachCombobox(input){
  if (input.dataset.combo) return;          // 防重复挂载
  input.dataset.combo = '1';
  input.setAttribute('autocomplete', 'off');
  var box = document.createElement('div');
  box.className = 'fund-dropdown';
  // 用相对定位容器包住 input
  var wrap = document.createElement('span');
  wrap.className = 'combo';
  input.parentNode.insertBefore(wrap, input);
  wrap.appendChild(input);
  wrap.appendChild(box);

  function hide(){ box.classList.remove('show'); box.innerHTML=''; }
  function render(q){
    if (!FUNDS.length || !q){ hide(); return; }
    var uq = q.toUpperCase();
    // 相关度打分：代码完全匹配(0)>代码前缀(1)>名称开头(2)>名称包含(3)>拼音包含(4)
    var scored = [];
    for (var i=0; i<FUNDS.length; i++){
      var f = FUNDS[i];
      var s = -1;
      if (f.code === q) s = 0;
      else if (f.code.indexOf(q)===0) s = 1;
      else if (f.name.indexOf(q)===0) s = 2;
      else if (f.name.indexOf(q)>=0) s = 3;
      else if (f.pinyin && f.pinyin.indexOf(uq)>=0) s = 4;
      if (s>=0) scored.push({f:f, s:s, i:i});
    }
    if (!scored.length){ hide(); return; }
    scored.sort(function(a,b){ return a.s-b.s || a.i-b.i; }); // 同分按原顺序
    var hits = scored.slice(0,20).map(function(x){ return x.f; });
    box.innerHTML = hits.map(function(f){
      return '<div class="fund-item" data-code="'+esc(f.code)+'"><span class="code">'+esc(f.code)+'</span>'+esc(f.name)+'</div>';
    }).join('');
    box.classList.add('show');
  }
  input.addEventListener('input', function(){ render(input.value.trim()); });
  input.addEventListener('focus', function(){ if(input.value.trim()) render(input.value.trim()); });
  input.addEventListener('blur', function(){ setTimeout(hide, 150); });
  box.addEventListener('mousedown', function(e){
    var item = e.target.closest('.fund-item');
    if (!item) return;
    e.preventDefault();
    input.value = item.getAttribute('data-code');
    hide();
    input.dispatchEvent(new Event('change'));
  });
}

var GRID_FIELDS = {
  dca: [["period","周期(月/周)","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"]],
  smart_dca: [["period","周期","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"],["ma_window","均线窗口(可多值)","120,250,500"],["k","k系数(可多值)","0.5,1.0,1.5"]],
  trend: [["short_window","短窗口(可多值)","10,20"],["long_window","长窗口(可多值)","60,120"],["amount","每次金额","1000"]],
  rsi: [["rsi_window","RSI周期(可多值)","14"],["oversold","超卖线(可多值)","25,30"],["overbought","超买线(可多值)","70,75"],["amount","每次金额","1000"]],
  adaptive: [["period","周期","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"]]
};
var ROW_FIELDS = {
  dca: [["period","周期","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"]],
  smart_dca: [["period","周期","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"],["ma_window","均线窗口","250"],["k","k系数","1.0"]],
  trend: [["short_window","短窗口","20"],["long_window","长窗口","60"],["amount","每次金额","1000"]],
  rsi: [["rsi_window","RSI周期","14"],["oversold","超卖线","30"],["overbought","超买线","70"],["amount","每次金额","1000"]],
  adaptive: [["period","周期","monthly"],["day","定投日","1"],["base_amount","每期金额","1000"]]
};
var iframe = document.getElementById('result');

// 两级 Tab：先选大类（基金/股票），再选子功能
function activateTab(tab){
  document.querySelectorAll('.tab').forEach(function(x){x.classList.remove('active');});
  document.querySelectorAll('.panel').forEach(function(x){x.classList.remove('active');});
  var btn = document.querySelector('.tab[data-tab="'+tab+'"]');
  if(btn) btn.classList.add('active');
  var panel = document.getElementById('panel-' + tab);
  if(panel) panel.classList.add('active');
}
document.querySelectorAll('.tab').forEach(function(t){
  t.addEventListener('click', function(){ activateTab(t.getAttribute('data-tab')); });
});
// 大类切换：显隐对应子 Tab 栏 + 同步卡片，并激活该大类的首个子 Tab
var GROUP_DEFAULT = { fund: 'single', stock: 's-diagnose', ai: 'ai' };
function activateGroup(g){
  document.querySelectorAll('.group').forEach(function(x){ x.classList.toggle('active', x.getAttribute('data-group') === g); });
  var isStock = g === 'stock', isAi = g === 'ai';
  document.getElementById('tabs-fund').style.display = isStock || isAi ? 'none' : '';
  document.getElementById('tabs-stock').style.display = isStock ? '' : 'none';
  document.getElementById('sync-card').style.display = isStock || isAi ? 'none' : '';
  document.getElementById('s-sync-card').style.display = isStock || isAi ? '' : 'none';
  activateTab(GROUP_DEFAULT[g]);
}
document.querySelectorAll('.group').forEach(function(gb){
  gb.addEventListener('click', function(){ activateGroup(gb.getAttribute('data-group')); });
});

// 单次：随策略显隐参数组
var singleStrat = document.querySelector('#f-single .strat');
function syncSingle(){
  var s = singleStrat.value;
  document.querySelectorAll('#f-single .params').forEach(function(g){
    var on = g.getAttribute('data-for').split(' ').indexOf(s) >= 0;
    g.style.display = on ? 'contents' : 'none';
    g.querySelectorAll('input,select').forEach(function(el){ el.disabled = !on; });
  });
}
singleStrat.addEventListener('change', syncSingle); syncSingle();
attachCombobox(document.querySelector('#f-single [name="fund_code"]'));
attachCombobox(document.getElementById('opt-fund'));
attachCombobox(document.getElementById('cmp-fund'));

function setBtn(btn, busy, label){ btn.disabled = busy; btn.textContent = busy ? '运行中…' : label; }
function showErr(e){ iframe.srcdoc = '<p style="color:#c0392b;padding:20px;font-family:sans-serif">请求失败: ' + e + '</p>'; }

// 单次运行 (GET)
document.getElementById('run-single').addEventListener('click', function(){
  var btn = this; var fd = new FormData(document.getElementById('f-single'));
  var qs = new URLSearchParams();
  for (var pair of fd.entries()) { if (pair[1] !== '') qs.append(pair[0], pair[1]); }
  setBtn(btn, true, '运行');
  fetch('/api/run?' + qs.toString()).then(function(r){return r.text();})
    .then(function(h){ iframe.srcdoc = h; }).catch(showErr)
    .finally(function(){ setBtn(btn, false, '运行'); });
});

// 对比：动态行
function strategySelect(cls){
  return '<select class="' + cls + '"><option value="dca">普通定投</option><option value="smart_dca" selected>智能定投</option><option value="trend">均线择时</option><option value="rsi">RSI超买超卖</option><option value="adaptive">自适应</option></select>';
}
function buildRowParams(div, strat){
  var holder = div.querySelector('.rowparams');
  holder.innerHTML = '';
  ROW_FIELDS[strat].forEach(function(f){
    holder.insertAdjacentHTML('beforeend',
      '<div class="field"><label>'+f[1]+'</label><input data-k="'+f[0]+'" value="'+f[2]+'"/></div>');
  });
}
function addCompareRow(){
  var div = document.createElement('div');
  div.className = 'crow';
  div.innerHTML = '<div class="row">'
    + '<div class="field"><label>名称</label><input class="rname" value="策略'+(document.querySelectorAll('.crow').length+1)+'"/></div>'
    + '<div class="field"><label>策略</label>'+strategySelect('rstrat')+'</div>'
    + '<div class="field"><label>基金(可空)</label><input class="rfund" placeholder="默认"/></div>'
    + '<span class="rowparams" style="display:contents"></span>'
    + '<button class="small del">删除</button></div>';
  document.getElementById('compare-rows').appendChild(div);
  var sel = div.querySelector('.rstrat');
  buildRowParams(div, sel.value);
  sel.addEventListener('change', function(){ buildRowParams(div, sel.value); });
  div.querySelector('.del').addEventListener('click', function(){ div.remove(); });
  attachCombobox(div.querySelector('.rfund'));
}
document.getElementById('add-row').addEventListener('click', addCompareRow);
addCompareRow(); addCompareRow();

document.getElementById('run-compare').addEventListener('click', function(){
  var btn = this;
  var runs = [];
  document.querySelectorAll('#compare-rows .crow').forEach(function(div){
    var run = { name: div.querySelector('.rname').value, strategy: div.querySelector('.rstrat').value };
    var fund = div.querySelector('.rfund').value.trim();
    if (fund) run.fund_code = fund;
    div.querySelectorAll('.rowparams input').forEach(function(inp){
      var k = inp.getAttribute('data-k'); var v = inp.value.trim();
      if (v === '') return;
      run[k] = (k === 'period') ? v : Number(v);
    });
    runs.push(run);
  });
  var payload = {
    fund_code: document.getElementById('cmp-fund').value,
    start: document.getElementById('cmp-start').value,
    end: document.getElementById('cmp-end').value,
    buy_rate: Number(document.getElementById('cmp-buy').value),
    initial_cash: Number(document.getElementById('cmp-cash').value),
    runs: runs
  };
  setBtn(btn, true, '运行对比');
  fetch('/api/compare', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(payload)})
    .then(function(r){return r.text();}).then(function(h){ iframe.srcdoc = h; }).catch(showErr)
    .finally(function(){ setBtn(btn, false, '运行对比'); });
});

// 寻优：随策略生成 CSV 参数框
var optStrat = document.getElementById('opt-strat');
function buildOptGrid(){
  var holder = document.getElementById('opt-grid'); holder.innerHTML = '';
  GRID_FIELDS[optStrat.value].forEach(function(f){
    holder.insertAdjacentHTML('beforeend',
      '<div class="field"><label>'+f[1]+'</label><input data-k="'+f[0]+'" value="'+f[2]+'"/></div>');
  });
}
optStrat.addEventListener('change', buildOptGrid); buildOptGrid();

document.getElementById('run-optimize').addEventListener('click', function(){
  var btn = this; var grid = {};
  document.querySelectorAll('#opt-grid input').forEach(function(inp){
    var v = inp.value.trim(); if (v !== '') grid[inp.getAttribute('data-k')] = v;
  });
  var payload = {
    fund_code: document.getElementById('opt-fund').value,
    start: document.getElementById('opt-start').value,
    end: document.getElementById('opt-end').value,
    buy_rate: Number(document.getElementById('opt-buy').value),
    initial_cash: Number(document.getElementById('opt-cash').value),
    strategy: optStrat.value,
    metric: document.getElementById('opt-metric').value,
    top_n: Number(document.getElementById('opt-topn').value),
    grid: grid
  };
  setBtn(btn, true, '运行寻优');
  fetch('/api/optimize', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(payload)})
    .then(function(r){return r.text();}).then(function(h){ iframe.srcdoc = h; }).catch(showErr)
    .finally(function(){ setBtn(btn, false, '运行寻优'); });
});

function renderSyncInto(boxId, items, emptyMsg){
  var box = document.getElementById(boxId);
  if(!Array.isArray(items) || !items.length){ box.innerHTML = '<span style="color:#7f8c8d">'+esc(emptyMsg)+'</span>'; return; }
  box.innerHTML = items.map(function(o){
    if(o.error) return '<div style="color:#c0392b">'+esc(o.code)+' 同步失败: '+esc(o.error)+'</div>';
    return '<div style="color:#1a7f37">'+esc(o.code)+' +'+o.added+' 条新 · 最新 '+esc(o.latest||'-')+'（共 '+o.total+'）</div>';
  }).join('');
}
function doSyncTo(url, boxId, emptyMsg, body, btn){
  var box = document.getElementById(boxId);
  var t = btn.textContent; btn.disabled = true; btn.textContent = '同步中…'; box.textContent = '同步中…';
  fetch(url, {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(body)})
    .then(function(r){ return r.json(); }).then(function(items){ renderSyncInto(boxId, items, emptyMsg); })
    .catch(function(e){ box.innerHTML = '<span style="color:#c0392b">同步请求失败: '+esc(String(e))+'</span>'; })
    .finally(function(){ btn.disabled = false; btn.textContent = t; });
}
document.getElementById('sync-all').addEventListener('click', function(){ doSyncTo('/api/sync', 'sync-result', '无可同步的基金（缓存为空）', {}, this); });
document.getElementById('sync-one').addEventListener('click', function(){
  var c = document.getElementById('sync-code').value.trim();
  if(!c){ document.getElementById('sync-result').innerHTML = '<span style="color:#c0392b">请先填基金代码</span>'; return; }
  doSyncTo('/api/sync', 'sync-result', '无可同步的基金（缓存为空）', {code:c}, this);
});
attachCombobox(document.getElementById('sync-code'));

function diagSignalColor(sig){
  if(sig && sig.indexOf('低吸')>=0) return '#27ae60';
  if(sig && sig.indexOf('高抛')>=0) return '#c0392b';
  return '#7f8c8d';
}
function renderPlan(p){
  if(!p || !p.current) return '';
  var c = p.current;
  var sc = diagSignalColor(c.signal);
  var rows = (p.tiers||[]).map(function(t){
    var hit = c.signal === t.label;
    var bg = hit ? 'background:#fff7e6;font-weight:700' : '';
    return '<tr style="'+bg+'"><td style="padding:4px 8px">'+esc(t.label)+'</td>'
      + '<td style="padding:4px 8px;text-align:right">'+t.nav.toFixed(4)+'</td>'
      + '<td style="padding:4px 8px;text-align:right">'+t.unit_nav.toFixed(4)+'</td>'
      + '<td style="padding:4px 8px">'+esc(t.action)+'</td></tr>';
  }).join('');
  return ''
    + '<div style="margin-top:14px;padding:12px;border:1px solid #eee;border-radius:8px">'
    + '<div style="font-size:1.1rem">当下：<strong style="color:'+sc+'">'+esc(c.signal)+'</strong>'
    + ' — '+esc(c.action)+'</div>'
    + '<div style="color:#5a6a7a;margin-top:4px">当前累计净值 <strong>'+c.nav.toFixed(4)+'</strong>'
    + ' · 单位净值 <strong>'+c.unit_nav.toFixed(4)+'</strong>（'+esc(c.date)+'）'
    + ' · z = '+c.z.toFixed(2)+'</div>'
    + '<div style="color:#5a6a7a;margin-top:2px">'+esc(c.next_hint)+'</div>'
    + '</div>'
    + '<div style="margin-top:10px;color:#34495e">波动带按<strong>累计净值</strong>口径（'+p.band_window+' 交易日）中轴 '+p.ma.toFixed(4)+' · σ '+p.sigma.toFixed(4)+'</div>'
    + '<table style="margin-top:6px;border-collapse:collapse;width:100%;font-size:.95rem">'
    + '<tr style="color:#7f8c8d;text-align:left"><th style="padding:4px 8px">信号</th>'
    + '<th style="padding:4px 8px;text-align:right">触发累计净值</th>'
    + '<th style="padding:4px 8px;text-align:right">≈单位净值</th><th style="padding:4px 8px">操作</th></tr>'
    + rows + '</table>'
    + '<div style="margin-top:8px;color:#5a6a7a">窗口内触发次数：低吸 '+p.buy_hits+' 次 · 高抛 '+p.sell_hits+' 次'
    +   '<span style="color:#95a5a6"> —— 这只说明这条线多久碰一次，<strong>不说明照它操作能否赚钱</strong>。</span></div>'
    + evidenceHtml(p.evidence)
    + '<div style="margin-top:8px;padding:8px 10px;background:#f3f7ff;border-radius:6px;color:#34495e">'+esc(p.caveat)+'</div>';
}

// 触发线到底有没有用：无未来函数的事件研究 + 无条件基准对比。
// 这一块是「低吸线 1.2345 / 买入 1000 元」这类具体指令的唯一真凭证 ——
// 缺了它，用户看到的就只是一个精确到 4 位小数的、没有证据的价格点位。
function evidenceHtml(e){
  if(!e){
    return '<div style="margin-top:8px;padding:8px 10px;background:#fffbf0;border-left:4px solid #b8860b;color:#5a4a1a">'
      + '⚠ 历史数据不足，<strong>无法检验这条线是否有效</strong>。上面的点位与金额仅是按 ±σ 机械计算的结果，没有任何证据支持。</div>';
  }
  var num = function(x, d){ return (x==null||!isFinite(x)) ? '—' : Number(x).toFixed(d==null?2:d); };
  var base = e.baseline_mean_forward;
  var edge = (e.buy_mean_forward!=null && base!=null) ? (e.buy_mean_forward - base) : null;
  // 超额 ≤ 0 → 这条线没跑赢"随便哪天买"，红色示警；否则中性
  var bad = (edge!=null && edge <= 0);
  var color = bad ? '#c0392b' : '#b8860b';
  var bg = bad ? '#fdecea' : '#fffbf0';

  return '<div style="margin-top:8px;padding:10px;background:'+bg+';border-left:4px solid '+color+';color:#34495e">'
    + '<div style="font-weight:600;color:#1a252f">这条线有用吗？（' + e.horizon_days + ' 日前瞻检验 · 滚动重算 · 无未来函数）</div>'
    + '<table style="margin-top:6px;border-collapse:collapse;width:100%;font-size:.9rem">'
    +   '<tr style="color:#7f8c8d;text-align:left"><th style="padding:3px 6px"></th>'
    +     '<th style="padding:3px 6px;text-align:right">触发次数</th>'
    +     '<th style="padding:3px 6px;text-align:right">其后平均收益</th>'
    +     '<th style="padding:3px 6px;text-align:right">胜率</th></tr>'
    +   '<tr><td style="padding:3px 6px">低吸线</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.buy_signals+'</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+num(e.buy_mean_forward)+'%</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+num(e.buy_win_rate,1)+'%</td></tr>'
    +   '<tr><td style="padding:3px 6px">高抛线</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.sell_signals+'</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+num(e.sell_mean_forward)+'%</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+num(e.sell_win_rate,1)+'%</td></tr>'
    +   '<tr style="border-top:1px solid #e0d8c0"><td style="padding:3px 6px"><strong>基准</strong>（随便哪天买）</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.sample_days+'</td>'
    +     '<td style="padding:3px 6px;text-align:right"><strong>'+num(base)+'%</strong></td>'
    +     '<td style="padding:3px 6px;text-align:right">'+num(e.baseline_win_rate,1)+'%</td></tr>'
    + '</table>'
    + (edge!=null
        ? '<div style="margin-top:6px;font-weight:600;color:'+color+'">低吸线相对基准的超额：'
          + (edge>=0?'+':'') + num(edge) + '%'
          + (bad ? ' —— 没跑赢「随便哪天买」，这条线不提供择时价值。' : '')
          + '</div>'
        : '')
    + '<div style="margin-top:6px;font-size:.88rem;color:#5a6a7a">'+esc(e.verdict)+'</div>'
    + '</div>';
}
function renderDiag(r){
  var box = document.getElementById('diag-result');
  if(!r || !r.regime){ box.innerHTML = '<span style="color:#c0392b">诊断失败</span>'; return; }
  var color = r.regime === '上涨趋势' ? '#c0392b' : (r.regime === '下跌趋势' ? '#27ae60' : '#7f8c8d');
  box.innerHTML =
    '<div style="font-size:1.4rem;font-weight:700;color:'+color+'">'+esc(r.regime)+'</div>'
    + '<div style="margin-top:8px;color:#34495e">区间收益 '+(r.window_return*100).toFixed(2)+'%'
    + ' · 年化波动 '+(r.annualized_vol*100).toFixed(2)+'%'
    + ' · 均线 '+esc(r.ma_relation)+'（'+r.window+' 交易日）</div>'
    + '<div style="margin-top:10px;font-size:1.05rem">建议策略：<strong>'+esc(r.rec_name)+'</strong></div>'
    + '<div style="color:#5a6a7a;margin-top:4px">'+esc(r.rationale)+'</div>'
    + renderPlan(r.plan);
}
document.getElementById('run-diagnose').addEventListener('click', function(){
  var btn = this;
  var fund = document.getElementById('diag-fund').value.trim();
  var win = document.getElementById('diag-window').value.trim();
  var band = document.getElementById('diag-band').value.trim();
  var base = document.getElementById('diag-base').value.trim();
  var sell = document.getElementById('diag-sell').value.trim();
  if(!fund){ document.getElementById('diag-result').innerHTML = '<span style="color:#c0392b">请先填基金代码</span>'; return; }
  var qs = new URLSearchParams({fund_code: fund});
  if(win) qs.append('window', win);
  if(band) qs.append('band_window', band);
  if(base) qs.append('base_amount', base);
  if(sell) qs.append('sell_pct', (parseFloat(sell)/100).toString());
  var t = btn.textContent; btn.disabled = true; btn.textContent = '诊断中…';
  document.getElementById('diag-result').textContent = '诊断中…';
  fetch('/api/regime?' + qs.toString())
    .then(function(res){ if(!res.ok) return res.text().then(function(t){ throw new Error(t); }); return res.json(); })
    .then(renderDiag)
    .catch(function(e){ document.getElementById('diag-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ btn.disabled = false; btn.textContent = t; });
});
attachCombobox(document.getElementById('diag-fund'));
function regimeColor(reg){ return reg === '上涨趋势' ? '#c0392b' : (reg === '下跌趋势' ? '#27ae60' : '#7f8c8d'); }
function pct(x){ return (x*100).toFixed(1) + '%'; }
function recCard(r, rank){
  var reg = r.regime || {};
  var plan = reg.plan;
  var rc = regimeColor(reg.regime);
  var b = r.best_strategy || {};
  var timing = '';
  if (plan && plan.current){
    var c = plan.current;
    timing = '<div style="margin-top:8px;color:#34495e">当前择时：'
      + '<strong style="color:'+rc+'">'+esc(reg.regime)+'</strong>'
      + ' · 低吸线 '+plan.buy.toFixed(4)+' · 高抛线 '+plan.sell.toFixed(4)
      + ' · 当下 <strong>'+esc(c.signal)+'</strong>（'+esc(c.action)+'）</div>';
  } else {
    timing = '<div style="margin-top:8px;color:#7f8c8d">当前择时：'+esc(reg.regime||'数据不足')+'（暂无波动带）</div>';
  }
  return '<div class="card" style="border-left:4px solid '+rc+'">'
    + '<div style="display:flex;align-items:baseline;gap:10px">'
    + '<span style="font-size:1.3rem;font-weight:700;color:#c0392b">#'+rank+'</span>'
    + '<span style="font-size:1.1rem;font-weight:600">'+esc(r.name)+'</span>'
    + '<span style="color:#7f8c8d">'+esc(r.code)+'</span>'
    + '<span style="margin-left:auto;color:#5a6a7a">综合评分 '+r.fund_score.toFixed(2)+'</span></div>'
    + '<div style="margin-top:8px">推荐策略：<strong style="background:#fdecea;color:#c0392b;padding:2px 10px;border-radius:12px">'+esc(b.name)+'</strong></div>'
    + '<div style="margin-top:6px;color:#34495e">样本外：收益 '+pct(b.oos_return)+' · 夏普 '+b.oos_sharpe.toFixed(2)+' · 回撤 '+pct(b.oos_mdd)
    + '<span style="color:#95a5a6">（训练段 收益 '+pct(b.is_return)+' · 夏普 '+b.is_sharpe.toFixed(2)+'）</span></div>'
    + timing
    + '<div style="margin-top:8px;color:#5a6a7a">依据：'+esc(r.rationale)+'</div>'
    + '<div style="margin-top:4px;color:#5a6a7a">节奏：'+esc(r.cadence_hint)+'</div>'
    + '</div>';
}
function renderRec(rep){
  var box = document.getElementById('rec-result');
  if (!rep || !Array.isArray(rep.top)){ box.innerHTML = '<span style="color:#c0392b">推荐生成失败</span>'; return; }
  if (!rep.top.length){
    box.innerHTML = '<div style="color:#c0392b">暂无可分析数据（已分析 '+rep.analyzed+'/'+rep.pool_size+'）。请先在上方「数据同步」同步精选池，或检查网络。</div>';
    return;
  }
  var head = '<div style="color:#5a6a7a;margin-bottom:10px">已分析 '+rep.analyzed+'/'+rep.pool_size
    + ' · 跳过 '+(rep.skipped||[]).length+' 只 · 生成于 '+esc(rep.generated)+'</div>';
  var cards = rep.top.map(function(r, i){ return recCard(r, i+1); }).join('');
  var foot = '<div class="hint" style="margin-top:6px;color:#c0392b">'+esc(rep.disclaimer)+'</div>';
  box.innerHTML = head + cards + foot;
}
document.getElementById('run-recommend').addEventListener('click', function(){
  var btn = this;
  var topn = document.getElementById('rec-topn').value.trim();
  var qs = new URLSearchParams();
  if (topn) qs.append('top_n', topn);
  var t = btn.textContent; setBtn(btn, true, '生成推荐');
  document.getElementById('rec-result').textContent = '分析中…（首次需联网抓取，请稍候）';
  fetch('/api/recommend?' + qs.toString())
    .then(function(res){ if(!res.ok) return res.text().then(function(t){ throw new Error(t); }); return res.json(); })
    .then(renderRec)
    .catch(function(e){ document.getElementById('rec-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '生成推荐'); });
});

// ===== 持仓概览 =====
//
// 这里曾经渲染「加仓 1200 元」这类醒目的红色金额徽章。那些金额完全由诊断页的 ±σ 波动带
// 驱动，而该信号经前瞻检验在每一只测试基金上都跑不赢「随便哪天买」。故不再渲染择时金额；
// 唯一还会出现的金额是「减仓(集中度)」—— 那是风险规则，不预测涨跌。
function money(x){ return (x==null) ? '-' : Number(x).toLocaleString('zh-CN',{maximumFractionDigits:0}); }
function hdActionColor(a){ return (a && a.indexOf('减仓')>=0) ? '#27ae60' : '#7f8c8d'; }
function hdTimingLines(a){
  var p = a.regime && a.regime.plan;
  if(!p) return '';
  return ' · 低吸线 '+p.buy.toFixed(4)+' · 高抛线 '+p.sell.toFixed(4);
}
function hdCard(a){
  var ac = hdActionColor(a.action);
  var b = a.best_strategy || {};
  var amtTxt = (a.suggest_amount!=null && a.suggest_amount>0) ? ' '+money(a.suggest_amount)+' 元' : '';
  // 该基金那条线的历史超额：为负则红字点明「没跑赢随便买」
  var edge = a.timing_edge;
  var edgeHtml = (edge==null)
    ? '<div style="margin-top:6px;color:#5a6a7a">'+esc(a.timing_note||'')+'</div>'
    : '<div style="margin-top:6px;padding:6px 8px;border-radius:6px;background:'
      + (edge<=0 ? '#fdecea' : '#fffbf0') + ';color:'+(edge<=0 ? '#c0392b' : '#5a4a1a')+'">'
      + '低吸线历史超额 <strong>'+(edge>=0?'+':'')+edge.toFixed(2)+'%</strong>'
      + (edge<=0 ? '（没跑赢「随便哪天买」）' : '')
      + '<div style="margin-top:2px;font-size:.88rem">'+esc(a.timing_note||'')+'</div></div>';

  return '<div class="card" style="border-left:4px solid '+ac+'">'
    + '<div style="display:flex;align-items:baseline;gap:10px;flex-wrap:wrap">'
    + '<span style="font-size:1.1rem;font-weight:700">'+esc(a.name)+'</span><span style="color:#7f8c8d">'+esc(a.code)+'</span>'
    + '<span style="margin-left:auto;font-size:1.05rem;font-weight:700;background:#f0f2f5;color:'+ac+';padding:2px 12px;border-radius:12px">'+esc(a.action)+amtTxt+'</span></div>'
    + '<div style="margin-top:8px;color:#34495e">持仓 '+money(a.amount)+' 元 · 收益 '+money(a.profit)+' 元 · 权重 '+(a.weight*100).toFixed(1)+'%</div>'
    + '<div style="margin-top:6px;color:#34495e">形态 '+esc((a.regime&&a.regime.regime)||'-')
    +   '｜波动带信号 <span style="color:#7f8c8d">'+esc(a.signal||'-')+'（仅描述，不驱动金额）</span>'+hdTimingLines(a)+'</div>'
    + edgeHtml
    + '<div style="margin-top:6px;color:#34495e">最优策略：<strong>'+esc(b.name||'-')+'</strong> · 样本外 收益 '+pct(b.oos_return||0)+' · 夏普 '+(b.oos_sharpe||0).toFixed(2)+' · 回撤 '+pct(b.oos_mdd||0)+'</div>'
    + '<div style="margin-top:6px;color:#5a6a7a">'+esc(a.rationale)+'</div></div>';
}
function renderHoldings(rep){
  var box = document.getElementById('hd-result');
  if(!rep || !rep.summary){ box.innerHTML = '<span style="color:#c0392b">生成失败</span>'; return; }
  var s = rep.summary, parts = [];
  var sumLine = '总持仓 '+money(s.total_amount)+' 元 · 持仓 '+s.holding_count+' 只';
  if(s.total_profit!=null) sumLine += ' · 持有收益 '+money(s.total_profit)+' 元';
  if(s.cumulative_profit!=null) sumLine += ' · 累计收益 '+money(s.cumulative_profit)+' 元';
  parts.push('<div class="card" style="margin-top:0"><div style="font-size:1.1rem;font-weight:600">组合汇总</div>'
    + '<div style="margin-top:8px;color:#34495e">'+esc(sumLine)+'</div>'
    + (s.total_trim>0
        ? '<div style="margin-top:6px;color:#34495e">集中度减仓合计 <strong style="color:#27ae60">'+money(s.total_trim)+'</strong> 元<span style="color:#7f8c8d">（风险规则，非择时）</span></div>'
        : '')
    + (s.concentration_note ? '<div style="margin-top:6px;color:#c0392b">'+esc(s.concentration_note)+'</div>' : '')
    // 不说清为什么没有「加仓 X 元」了，用户会以为功能坏了
    + '<div style="margin-top:10px;padding:8px 10px;background:#fffbf0;border-left:4px solid #b8860b;color:#5a4a1a;font-size:.9rem">'
    +   esc(s.timing_disclosure||'') + '</div>'
    + '</div>');
  if(!rep.advices.length){
    var sk = (rep.skipped&&rep.skipped.length) ? '（跳过 '+rep.skipped.length+' 只：'+esc(rep.skipped.join(', '))+'）' : '';
    parts.push('<div style="color:#c0392b">无可分析持仓'+sk+'。请检查基金代码，或先在「数据同步」同步净值。</div>');
  } else {
    parts.push(rep.advices.map(hdCard).join(''));
    if(rep.skipped && rep.skipped.length)
      parts.push('<div class="hint" style="margin-top:6px">跳过 '+rep.skipped.length+' 只（加载失败/数据不足）：'+esc(rep.skipped.join(', '))+'</div>');
  }
  parts.push('<div class="hint" style="margin-top:6px;color:#c0392b">'+esc(rep.disclaimer)+'</div>');
  box.innerHTML = parts.join('');
}
function addHoldingRow(){
  var div = document.createElement('div');
  div.className = 'crow';
  div.innerHTML = '<div class="row">'
    + '<div class="field"><label>基金代码</label><input class="hd-code" placeholder="如 161725"/></div>'
    + '<div class="field"><label>持有金额(元)</label><input type="number" class="hd-amt" placeholder="选填"/></div>'
    + '<div class="field"><label>持有收益(元)</label><input type="number" class="hd-pft" placeholder="选填"/></div>'
    + '<button class="small del">删除</button></div>';
  document.getElementById('hd-rows').appendChild(div);
  div.querySelector('.del').addEventListener('click', function(){ div.remove(); });
  attachCombobox(div.querySelector('.hd-code'));
}
document.getElementById('hd-add').addEventListener('click', addHoldingRow);
addHoldingRow(); addHoldingRow();

document.getElementById('run-holdings').addEventListener('click', function(){
  var btn = this, holdings = [];
  document.querySelectorAll('#hd-rows .crow').forEach(function(div){
    var code = div.querySelector('.hd-code').value.trim();
    if(!code) return;
    var amt = div.querySelector('.hd-amt').value.trim();
    var pft = div.querySelector('.hd-pft').value.trim();
    holdings.push({ code: code, amount: amt===''?0:Number(amt), profit: pft===''?0:Number(pft) });
  });
  if(!holdings.length){ document.getElementById('hd-result').innerHTML = '<span style="color:#c0392b">请先添加至少一只持仓基金</span>'; return; }
  var payload = { holdings: holdings };
  var t = document.getElementById('hd-total').value.trim(); if(t!=='') payload.total_amount = Number(t);
  var pf = document.getElementById('hd-profit').value.trim(); if(pf!=='') payload.total_profit = Number(pf);
  var cu = document.getElementById('hd-cum').value.trim(); if(cu!=='') payload.cumulative_profit = Number(cu);
  setBtn(btn, true, '生成概览');
  document.getElementById('hd-result').textContent = '分析中…（首次联网抓取，请稍候）';
  fetch('/api/holdings', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(payload)})
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(function(rep){
      renderHoldings(rep);
      window.hdLastPayload = payload;
      document.getElementById('hd-save-wrap').style.display = 'block';
      document.getElementById('hd-save-msg').textContent = '';
    })
    .catch(function(e){ document.getElementById('hd-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '生成概览'); });
});

document.getElementById('hd-save').addEventListener('click', function(){
  if(!window.hdLastPayload){ return; }
  var btn = this; setBtn(btn, true, '保存到历史');
  fetch('/api/holdings/save', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(window.hdLastPayload)})
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(function(){ document.getElementById('hd-save-msg').style.color = '#27ae60'; document.getElementById('hd-save-msg').textContent = '已保存到历史'; loadHdHistory(); })
    .catch(function(e){ document.getElementById('hd-save-msg').style.color='#c0392b'; document.getElementById('hd-save-msg').textContent = '保存失败：'+String(e.message||e); })
    .finally(function(){ setBtn(btn, false, '保存到历史'); });
});

function loadHdHistory(){
  fetch('/api/holdings/history')
    .then(function(res){ return res.ok ? res.json() : []; })
    .then(function(list){
      var box = document.getElementById('hd-hist');
      if(!list.length){ box.innerHTML = '<span class="hint">暂无历史记录</span>'; return; }
      var html = '<table style="width:100%;border-collapse:collapse">';
      list.forEach(function(r){
        html += '<tr style="border-bottom:1px solid #eee"><td style="padding:6px 8px;color:#7f8c8d">'+esc(r.created_at)+'</td><td style="padding:6px 8px">'+esc(r.summary)+'</td><td style="padding:6px 8px"><button class="small hd-hist-view" data-id="'+r.id+'">查看</button></td></tr>';
      });
      html += '</table>';
      box.innerHTML = html;
      box.querySelectorAll('.hd-hist-view').forEach(function(b){
        b.addEventListener('click', function(){ viewHdHistory(b.getAttribute('data-id')); });
      });
    });
}

function viewHdHistory(id){
  fetch('/api/holdings/history/'+id)
    .then(function(res){ if(!res.ok) throw new Error('记录不存在'); return res.json(); })
    .then(function(j){ renderHoldings(j.report); document.getElementById('hd-result').scrollIntoView({behavior:'smooth'}); })
    .catch(function(e){ document.getElementById('hd-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; });
}

document.getElementById('hd-hist-load').addEventListener('click', loadHdHistory);

// ===== 股票 Tab =====
// 股票代码服务端搜索补全（无全量清单，按 q 查 /api/stock/search）
var stockMarkets = {
  cn: {name:'沪深', currency:'CNY 人民币', placeholder:'如 600519 / 000001 / 300750', codes:[['600519','贵州茅台'],['000001','平安银行'],['300750','宁德时代']]},
  us: {name:'美股', currency:'USD 美元', placeholder:'如 AAPL / NVDA / us.TSLA', codes:[['AAPL','苹果'],['MSFT','微软'],['NVDA','英伟达'],['TSLA','特斯拉'],['AMZN','亚马逊'],['GOOGL','谷歌']]},
  hk: {name:'港股', currency:'HKD 港元', placeholder:'如 00700 / 09988', codes:[['00700','腾讯控股'],['09988','阿里巴巴']]}
};
function inputMarket(input){
  var select = document.getElementById(input.id.replace('-code','-market'));
  return select ? select.value : '';
}
function matchesStockMarket(item, market){
  var n = item.secid && item.secid.market;
  return !market || (market==='cn' && (n===0 || n===1)) || (market==='us' && [105,106,107].indexOf(n)>=0) || (market==='hk' && n===116);
}
function updateStockMarket(prefix){
  var input = document.getElementById(prefix+'-code');
  var info = stockMarkets[document.getElementById(prefix+'-market').value];
  input.value = ''; input.placeholder = info.placeholder;
  input.dispatchEvent(new Event('input'));
  document.getElementById(prefix+'-result').innerHTML = '';
  if(prefix==='sd'){
    document.getElementById('stock-shortcuts').innerHTML = '<span class="hint">'+esc(info.name)+'</span>' + info.codes.map(function(pair){return '<button type="button" data-stock-code="'+esc(pair[0])+'">'+esc(pair[1])+' '+esc(pair[0])+'</button>';}).join('');
    document.getElementById('sd-market-note').textContent = info.name+'日线分析 · '+info.currency+' · 行情日期以所选市场数据源为准';
  }
  if(prefix==='sb'){
    document.getElementById('sb-cash').parentNode.querySelector('label').textContent = '初始资金（'+info.currency+'）';
  }
}
function attachStockCombobox(input){
  if (input.dataset.combo) return;
  input.dataset.combo = '1';
  input.setAttribute('autocomplete','off');
  var box = document.createElement('div'); box.className = 'fund-dropdown';
  var wrap = document.createElement('span'); wrap.className = 'combo';
  input.parentNode.insertBefore(wrap, input); wrap.appendChild(input); wrap.appendChild(box);
  var timer = null;
  function hide(){ box.classList.remove('show'); box.innerHTML=''; }
  function query(q){
    if(!q){ hide(); return; }
    var market = inputMarket(input);
    fetch('/api/stock/search?q=' + encodeURIComponent(q))
      .then(function(r){ return r.json(); })
      .then(function(list){
        if(market!==inputMarket(input) || q!==input.value.trim()) return;
        if(Array.isArray(list)) list = list.filter(function(s){return matchesStockMarket(s, market);});
        if(!Array.isArray(list) || !list.length){ hide(); return; }
        box.innerHTML = list.slice(0,20).map(function(s){
          return '<div class="fund-item" data-code="'+esc(s.code)+'"><span class="code">'+esc(s.code)+'</span>'+esc(s.name)+' <span style="color:#95a5a6">'+esc(s.market_name||'')+'</span></div>';
        }).join('');
        box.classList.add('show');
      }).catch(function(){ hide(); });
  }
  input.addEventListener('input', function(){ var v=input.value.trim(); clearTimeout(timer); timer=setTimeout(function(){ query(v); }, 200); });
  input.addEventListener('blur', function(){ setTimeout(hide, 150); });
  box.addEventListener('mousedown', function(e){
    var it = e.target.closest('.fund-item'); if(!it) return;
    e.preventDefault(); input.value = it.getAttribute('data-code'); hide(); input.dispatchEvent(new Event('change'));
  });
}

function sSignalColor(sig){ if(sig&&sig.indexOf('买入')>=0) return '#c0392b'; if(sig&&sig.indexOf('卖出')>=0) return '#27ae60'; return '#7f8c8d'; }
function actionText(a){ return a==='buy' ? '买入信号' : (a==='sell' ? '卖出信号' : '观望'); }
function trendColor(tr){ return tr==='上涨' ? '#c0392b' : (tr==='下跌' ? '#27ae60' : '#7f8c8d'); }
function pf(x){ return (x==null || !isFinite(x)) ? '∞' : Number(x).toFixed(2); }

function renderStockDiag(d){
  var box = document.getElementById('sd-result');
  if(!d || !d.signal){ box.innerHTML = '<span style="color:#c0392b">诊断失败</span>'; return; }
  var tc = trendColor(d.trend), sc = sSignalColor(d.signal);
  box.innerHTML =
    '<div style="display:flex;gap:12px;align-items:baseline;flex-wrap:wrap"><span style="font-size:1.3rem;font-weight:700;color:'+tc+'">'+esc(d.trend)+'</span>'
    + '<span style="font-size:1.2rem;font-weight:700;color:'+sc+'">'+esc(d.signal)+'</span>'
    + '<span style="color:'+sc+'">'+esc(actionText(d.action))+'</span>'
    + '<span style="color:#7f8c8d">'+esc(d.market||'')+' · '+esc(d.code)+' · '+esc(d.date)+'</span></div>'
    + '<div style="margin-top:8px;color:#34495e">价 '+d.price.toFixed(3)+' '+esc(d.currency||'')+'（指标用价 '+d.adj_price.toFixed(3)+'）· '+esc(d.ma_relation)+' · MA短 '+d.ma_short.toFixed(2)+' / 长 '+d.ma_long.toFixed(2)+'</div>'
    + (d.market_note ? '<div class="hint" style="margin-top:6px">'+esc(d.market_note)+'</div>' : '')
    + (d.price_basis ? '<div class="hint" style="margin-top:6px">价格口径：'+esc(d.price_basis)+'</div>' : '')
    + '<div style="margin-top:6px;color:#34495e">布林 z '+d.boll_z.toFixed(2)+'（下 '+d.boll_lower.toFixed(2)+' / 中 '+d.boll_mid.toFixed(2)+' / 上 '+d.boll_upper.toFixed(2)+'）· RSI '+d.rsi.toFixed(1)+' · MACD柱 '+d.macd_hist.toFixed(3)+'</div>'
    + '<div style="margin-top:8px;color:#5a6a7a">'+esc(d.rationale)+'</div>'
    + '<div id="stock-history-chart" style="margin-top:16px"></div>'
    + forecastHtml(d.forecast)
    + trackingHtml(d.tracking, d.tracking_error)
    + sigEvidenceHtml(d.evidence)
    + '<div style="margin-top:8px;padding:8px 10px;background:#f3f7ff;border-radius:6px;color:#34495e">'+esc(d.caveat)+'</div>'
    + '<div style="margin-top:10px"><button class="small" id="sd-ticket-btn">生成工单</button></div>';
  var tbtn = document.getElementById('sd-ticket-btn');
  if (tbtn) tbtn.addEventListener('click', function(){
    var side = d.action === 'sell' ? 'sell' : 'buy';
    var prefix = d.action === 'hold' ? '诊断为观望。' : '';
    var reason = clipChars(prefix + '个股诊断:' + (d.signal||'') + ',' + (d.rationale||''), 500);
    openTicketModal({ code: d.code, name: d.name || '', side: side, reason: reason, aiNote: null });
  });
  renderStockHistory(document.getElementById('stock-history-chart'), d);
}

function stockHistorySeries(history, basis){
  var rows = (history || []).filter(function(p){return p && typeof p.date==='string' && Number.isFinite(p[basis]) && p[basis]>0;}).slice().sort(function(a,b){return a.date.localeCompare(b.date);});
  var sum20=0, sum60=0;
  return rows.map(function(p,i){
    var value=p[basis]; sum20+=value; sum60+=value;
    if(i>=20) sum20-=rows[i-20][basis];
    if(i>=60) sum60-=rows[i-60][basis];
    return {date:p.date, value:value, ma20:i>=19?sum20/20:null, ma60:i>=59?sum60/60:null};
  });
}

function renderStockHistory(container, diagnosis){
  if(!container) return;
  if(!diagnosis.history || !diagnosis.history.length){container.innerHTML='<div class="hint">暂无历史价格数据</div>';return;}
  var windowSize=120, basis='close';
  function draw(){
    var all=stockHistorySeries(diagnosis.history,basis);
    var rows=windowSize?all.slice(-windowSize):all;
    if(!rows.length){container.innerHTML='<div class="hint">暂无有效历史价格数据</div>';return;}
    var width=900,height=320,left=78,right=20,top=20,bottom=40;
    var values=[]; rows.forEach(function(p){['value','ma20','ma60'].forEach(function(k){if(p[k]!=null) values.push(p[k]);});});
    var low=Math.min.apply(null,values),high=Math.max.apply(null,values);
    var pad=Math.max((high-low)*0.08,Math.abs(high)*0.005,0.01);low-=pad;high+=pad;
    var x=function(i){return rows.length===1?(left+width-right)/2:left+i*(width-left-right)/(rows.length-1);};
    var y=function(v){return top+(high-v)*(height-top-bottom)/(high-low);};
    var num=function(v){return v==null?'—':v.toFixed(3);};
    var line=function(key,color){var points=rows.map(function(p,i){return p[key]==null?null:x(i).toFixed(2)+','+y(p[key]).toFixed(2);}).filter(Boolean);return '<polyline fill="none" stroke="'+color+'" stroke-width="2" points="'+points.join(' ')+'"/>';};
    var svg='<svg viewBox="0 0 '+width+' '+height+'" style="width:100%;height:auto;display:block;touch-action:pan-y" role="img" tabindex="0" aria-label="历史价格趋势图，可使用左右方向键查看数据">';
    for(var i=0;i<=4;i++){
      var v=low+(high-low)*i/4,py=y(v);
      svg+='<line x1="'+left+'" y1="'+py+'" x2="'+(width-right)+'" y2="'+py+'" stroke="#e5eaf0"/><text x="'+(left-8)+'" y="'+(py+4)+'" text-anchor="end" font-size="12" fill="#64748b">'+num(v)+'</text>';
    }
    svg+=line('value','#2563eb')+line('ma20','#d97706')+line('ma60','#7c3aed');
    if(rows.length===1) svg+='<circle cx="'+x(0)+'" cy="'+y(rows[0].value)+'" r="3" fill="#2563eb"/>';
    var ticks=Array.from(new Set([0,Math.floor((rows.length-1)/2),rows.length-1]));
    ticks.forEach(function(i){svg+='<text x="'+x(i)+'" y="'+(height-12)+'" text-anchor="'+(i===0?'start':i===rows.length-1?'end':'middle')+'" font-size="12" fill="#64748b">'+esc(rows[i].date)+'</text>';});
    svg+='<line data-crosshair x1="0" y1="'+top+'" x2="0" y2="'+(height-bottom)+'" stroke="#64748b" stroke-dasharray="4 4" visibility="hidden"/></svg>';
    var change=(rows[rows.length-1].value/rows[0].value-1)*100;
    container.innerHTML='<div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap"><strong>历史趋势 · '+esc(diagnosis.market||'')+' · '+esc(diagnosis.currency||'')+'</strong>'
      +[60,120,250,0].map(function(n){return '<button type="button" data-window="'+n+'" aria-pressed="'+(windowSize===n)+'" style="padding:4px 9px;border:1px solid #cbd5e1;border-radius:5px;background:'+(windowSize===n?'#dbeafe':'white')+'">'+(n?n+'交易日':'全部')+'</button>';}).join('')
      +'<label>价格 <select data-basis aria-label="趋势图价格口径"><option value="close"'+(basis==='close'?' selected':'')+'>原始收盘价</option><option value="adj_close"'+(basis==='adj_close'?' selected':'')+'>指标用价</option></select></label></div>'
      +'<div class="hint" style="margin-top:8px">'+esc(rows[0].date)+' 至 '+esc(rows[rows.length-1].date)+' · '+rows.length+' 条日线 · 区间价格变化 '+(change>=0?'+':'')+change.toFixed(2)+'%（不含交易成本）</div>'
      +'<div class="hint" style="margin-top:5px"><span style="color:#2563eb">━━ 价格</span>　<span style="color:#d97706">━━ MA20</span>　<span style="color:#7c3aed">━━ MA60</span> · 横轴按交易记录等距排列</div>'
      +svg+'<div data-readout style="min-height:24px;font-size:.9rem;color:#334155"></div>'
      +'<div class="hint">历史行情，非未来预测。'+(basis==='close'?'原始收盘价未复权，拆股或分红可能造成跳变。':esc(diagnosis.price_basis||'复权状态未确认'))+' 均线使用当前价格口径的完整历史计算；不足窗口时不显示。</div>';
    container.querySelectorAll('[data-window]').forEach(function(button){button.addEventListener('click',function(){windowSize=Number(button.dataset.window);draw();});});
    container.querySelector('[data-basis]').addEventListener('change',function(){basis=this.value;draw();});
    var chart=container.querySelector('svg'),selected=rows.length-1;
    function show(i){selected=Math.max(0,Math.min(rows.length-1,i));var p=rows[selected];
      container.querySelector('[data-readout]').textContent=p.date+' · 价格 '+num(p.value)+' '+(diagnosis.currency||'')+' · MA20 '+num(p.ma20)+' · MA60 '+num(p.ma60);
      var cross=container.querySelector('[data-crosshair]');cross.setAttribute('x1',x(selected));cross.setAttribute('x2',x(selected));cross.setAttribute('visibility','visible');
    }
    chart.addEventListener('pointermove',function(event){var rect=chart.getBoundingClientRect();var px=(event.clientX-rect.left)*width/rect.width;show(Math.round((px-left)/(width-left-right)*(rows.length-1)));});
    chart.addEventListener('keydown',function(event){if(event.key==='ArrowLeft'||event.key==='ArrowRight'){event.preventDefault();show(selected+(event.key==='ArrowLeft'?-1:1));}});
    show(selected);
  }
  draw();
}

function trackingHtml(report, error){
  if(error) return '<div class="hint" style="margin-top:12px;color:#b45309">'+esc(error)+'；本次预测未确认成功登记。</div>';
  if(!report) return '';
  var percent=function(v){return v==null?'—':(v*100).toFixed(1)+'%';};
  var decimal=function(v){return v==null?'—':v.toFixed(3);};
  return '<div style="margin-top:12px;padding:12px;border:1px solid #cbd5e1;border-radius:8px">'
    +'<strong>实际预测跟踪 · 最近 '+report.window_days+' 天</strong><div class="hint">模型版本：'+esc(report.model_version)+' · 刷新不改写首次预测</div>'
    +report.horizons.map(function(h){
      var bins=h.calibration.filter(function(b){return b.samples>0;});
      return '<div style="margin-top:12px"><strong>'+h.horizon+'日预测</strong> · 已核验 '+h.samples+' · 待到期 '+h.pending+' · 暂定 '+h.provisional+' · 排除 '+h.excluded
        +'<div class="hint">命中率 '+percent(h.hit_rate)+' · 历史频率基准 '+percent(h.baseline_hit_rate)+' · 恒预测上涨 '+percent(h.always_up_hit_rate)+'</div>'
        +'<div class="hint">概率误差 Brier '+decimal(h.brier)+' · 基准 '+decimal(h.baseline_brier)+'（越低越好；固定50%基准为0.250）</div>'
        +(h.origin_dates<30?'<div class="hint" style="color:#b45309">'+(h.samples===0?'尚无到期且满足质量要求的预测，不能报告实际命中率。':'不同起点日期少于30个，证据不足；不同起点的收益区间仍可能重叠。')+'</div>':'')
        +(bins.length?'<div style="overflow-x:auto"><table style="width:100%;margin-top:6px;font-size:.85rem;text-align:left"><thead><tr><th>预测概率范围</th><th>次数</th><th>平均预测</th><th>实际上涨</th></tr></thead><tbody>'+bins.map(function(b){return '<tr><td>'+percent(b.lower)+'–'+percent(b.upper)+'</td><td>'+b.samples+'</td><td>'+percent(b.mean_probability)+'</td><td>'+percent(b.actual_up_rate)+'</td></tr>';}).join('')+'</tbody></table></div>':'')+'</div>';
    }).join('')
    +'<details style="margin-top:10px"><summary>最近20条首次预测记录</summary><div style="overflow-x:auto"><table style="width:100%;font-size:.85rem;text-align:left"><thead><tr><th>登记时间 UTC</th><th>行情起点</th><th>期限</th><th>首次概率</th><th>状态</th><th>到期日期</th><th>区间变化</th></tr></thead><tbody>'
    +(report.recent||[]).map(function(r){return '<tr title="'+esc(r.note||'')+'"><td>'+esc(r.created_at)+'</td><td>'+esc(r.as_of)+'</td><td>'+r.horizon+'日</td><td>'+percent(r.probability)+'</td><td>'+esc(({pending:'待到期',verified:'已核验',excluded:'已排除',provisional:'暂定'})[r.status]||r.status)+'</td><td>'+esc(r.target_date||'—')+'</td><td>'+percent(r.actual_return)+'</td></tr>';}).join('')
    +'</tbody></table></div></details><div class="hint" style="margin-top:10px">'+esc(report.note)+'</div></div>';
}

function forecastHtml(f){
  if(!f) return '';
  var pct = function(v){ return (Number(v)*100).toFixed(0)+'%'; };
  var signed = function(v){ return (v>=0?'+':'')+(Number(v)*100).toFixed(1)+'%'; };
  var hit = function(e){
    if(!e || e.hit_rate==null) return '样本不足';
    var edge = e.edge==null ? '' : '，超基准 '+(e.edge>=0?'+':'')+pct(e.edge);
    return pct(e.hit_rate)+'（'+e.samples+'次'+edge+'）';
  };
  return '<div style="margin-top:10px;padding:10px;background:#f3f7ff;border-left:4px solid #2980b9;color:#34495e">'
    + '<div style="font-weight:600">方向概率模型 · 当前'+esc(f.regime)+'行情</div>'
    + (f.market_filter ? '<div style="margin-top:4px;color:#5a6a7a">市场过滤：'+esc(f.market_filter)+' · 个股相对强弱 '+signed(f.relative_return_20d||0)+'</div>' : '')
    + '<div style="margin-top:5px">未来 5 日上涨概率 <strong>'+pct(f.up_probability_5d)+'</strong>（历史回放命中 '+hit(f.evidence_5d)+'）'
    + ' · 未来 20 日上涨概率 <strong>'+pct(f.up_probability_20d)+'</strong>（历史回放命中 '+hit(f.evidence_20d)+'）</div>'
    + '<div style="margin-top:5px;font-size:.88rem">'+esc(f.rationale)+'</div>'
    + '<div style="margin-top:5px;font-size:.85rem;color:#7f8c8d">'+esc(f.caveat)+'</div></div>';
}

// 这套技术信号（布林+RSI+MACD 打分）到底有没有用。
//
// 与基金侧的 ±σ 波动带不同：那条线被前瞻检验一边倒地证伪了（每只基金都跑不赢「随便哪天买」），
// 择时金额已因此移除。股票这套是另一个信号 —— 实测 5 只 A 股超额 -0.67% ~ +3.06%，3 正 2 负，
// **既没被证伪、也远谈不上被证实**（样本仅 2.6 年、只数少、样本内、均值几乎全靠一只撑着）。
// 所以金额保留，但必须把逐只的超额摆在用户面前。
function sigEvidenceHtml(e){
  if(!e){
    return '<div style="margin-top:8px;padding:8px 10px;background:#fffbf0;border-left:4px solid #b8860b;color:#5a4a1a">'
      + '⚠ K线历史不足，<strong>无法检验这个信号是否有效</strong>。上面的买卖信号没有任何证据支持。</div>';
  }
  var n = function(x,d){ return (x==null||!isFinite(x)) ? '—' : Number(x).toFixed(d==null?2:d); };
  var edge = e.buy_edge;
  var bad = (edge!=null && edge <= 0);
  var color = bad ? '#c0392b' : '#b8860b';
  var bg = bad ? '#fdecea' : '#fffbf0';

  return '<div style="margin-top:8px;padding:10px;background:'+bg+';border-left:4px solid '+color+';color:#34495e">'
    + '<div style="font-weight:600;color:#1a252f">这个信号有用吗？（'+e.horizon_days+' 日前瞻 · 逐时点重算 · 无未来函数）</div>'
    + '<table style="margin-top:6px;border-collapse:collapse;width:100%;font-size:.9rem">'
    +   '<tr style="color:#7f8c8d;text-align:left"><th style="padding:3px 6px"></th>'
    +     '<th style="padding:3px 6px;text-align:right">次数</th>'
    +     '<th style="padding:3px 6px;text-align:right">其后平均收益</th>'
    +     '<th style="padding:3px 6px;text-align:right">胜率</th></tr>'
    +   '<tr><td style="padding:3px 6px">买入信号</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.buy_signals+'</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+n(e.buy_mean_forward)+'%</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+n(e.buy_win_rate,1)+'%</td></tr>'
    +   '<tr><td style="padding:3px 6px">卖出信号</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.sell_signals+'</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+n(e.sell_mean_forward)+'%</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+n(e.sell_win_rate,1)+'%</td></tr>'
    +   '<tr style="border-top:1px solid #e0d8c0"><td style="padding:3px 6px"><strong>基准</strong>（随便哪天买）</td>'
    +     '<td style="padding:3px 6px;text-align:right">'+e.sample_days+'</td>'
    +     '<td style="padding:3px 6px;text-align:right"><strong>'+n(e.baseline_mean_forward)+'%</strong></td>'
    +     '<td style="padding:3px 6px;text-align:right">'+n(e.baseline_win_rate,1)+'%</td></tr>'
    + '</table>'
    + (edge!=null
        ? '<div style="margin-top:6px;font-weight:600;color:'+color+'">买入信号相对基准的超额：'
          + (edge>=0?'+':'')+n(edge)+'%'
          + (bad ? ' —— 没跑赢「随便哪天买」，这只股票上它不提供择时价值。' : '')
          + '</div>'
        : '')
    + '<div style="margin-top:6px;font-size:.88rem;color:#5a6a7a">'+esc(e.verdict)+'</div>'
    + '<div style="margin-top:6px;font-size:.85rem;color:#7f8c8d">注：诊断页给出的「加仓 X 元」金额，其仓位比例（10%~30% 分档）是<strong>没有依据的经验取值</strong> —— 即使信号有效，这个金额也未经验证。</div>'
    + '</div>';
}
function renderStockRun(o){
  var box = document.getElementById('sb-result');
  if(!o || !o.summary){ box.innerHTML = '<span style="color:#c0392b">回测失败</span>'; return; }
  var s = o.summary, ts = o.trade_stats || {};
  var rj = o.rejected || [];
  var rjNames = {limit_up:'涨停买不进', limit_down:'跌停卖不出', no_prev_close:'首日无前收', below_one_lot:'资金不足一手', nothing_sellable:'T+1 不可卖', no_price:'无报价', unsupported_qty:'数量类型不支持'};
  var rjCnt = {};
  rj.forEach(function(r){ rjCnt[r.reason] = (rjCnt[r.reason]||0) + 1; });
  var rjHtml = rj.length
    ? '<div style="margin-top:6px;color:#b8860b">未成交订单 '+rj.length+' 笔：'+Object.keys(rjCnt).map(function(k){ return (rjNames[k]||k)+' '+rjCnt[k]; }).join(' · ')+'</div>'
    : '';
  var execHtml = o.execution === 'a_share'
    ? '<div style="margin-top:6px;color:#7f8c8d;font-size:.9em">成交口径：A 股 · 当日开盘价 +0.1% 滑点 · 整手 · 开盘涨跌停不成交 · T+1</div>'
    : '';
  box.innerHTML = '<div class="card" style="margin-top:0">'
    + '<div style="font-size:1.1rem;font-weight:600">'+esc(o.code)+' · '+esc(o.name)+'</div>'
    + '<div style="margin-top:8px;color:#34495e">总收益 '+pct(s.total_return)+' · 年化 '+pct(s.annualized)+' · 夏普 '+s.sharpe.toFixed(2)+' · 最大回撤 '+pct(s.max_drawdown)+'</div>'
    + '<div style="margin-top:6px;color:#34495e">投入 '+s.total_contributed.toFixed(0)+' · 期末 '+s.final_equity.toFixed(0)+' · 成交 '+s.trade_count+' 笔</div>'
    + '<div style="margin-top:6px;color:#5a6a7a">交易统计：卖出 '+(ts.round_trips||0)+' 次 · 胜率 '+pct(ts.win_rate||0)+' · 盈亏比 '+pf(ts.profit_factor)+' · 实现盈亏 '+(ts.realized_pnl||0).toFixed(0)+'</div>'
    + rjHtml + execHtml
    + '</div>';
}
function sCard(r, rank){
  var d = r.diagnosis || {}, b = r.best_strategy || {}, tc = trendColor(d.trend);
  var extra = '';
  if (r.profile){
    var prof = r.profile, bits = [];
    if (prof.roe_streak != null && prof.roe_streak > 0) bits.push('ROE 连续 '+prof.roe_streak+' 年≥15%');
    if (prof.profit_cagr != null && isFinite(prof.profit_cagr)) bits.push('净利5年CAGR '+prof.profit_cagr.toFixed(1)+'%');
    if (prof.pe_percentile != null && isFinite(prof.pe_percentile)) bits.push('PE 自身历史分位 '+(prof.pe_percentile*100).toFixed(0)+'%');
    if (bits.length) extra = '<div style="margin-top:6px;color:#2c6e49">基本面（历史事实，非预测）：'+esc(bits.join(' · '))+'</div>';
    else extra = '<div style="margin-top:6px;color:#2c6e49">基本面：已通过闸门（无突出可核验项）</div>';
  } else if (r.gate && r.gate.kind === 'NotApplicable'){
    extra = '<div style="margin-top:6px"><span style="background:#eef1f4;color:#7f8c8d;padding:1px 8px;border-radius:10px;font-size:.85rem">基本面闸门不适用：'+esc(r.gate.reason||'')+'</span></div>';
  }
  return '<div class="card" style="border-left:4px solid '+tc+'">'
    + '<div style="display:flex;align-items:baseline;gap:10px;flex-wrap:wrap"><span style="font-size:1.3rem;font-weight:700;color:#c0392b">#'+rank+'</span>'
    + '<span style="font-size:1.1rem;font-weight:600">'+esc(r.name)+'</span><span style="color:#7f8c8d">'+esc(r.code)+'</span>'
    + '<span style="margin-left:auto;color:#5a6a7a">综合评分 '+r.stock_score.toFixed(2)+'</span></div>'
    + '<div style="margin-top:8px">最优策略：<strong style="background:#fdecea;color:#c0392b;padding:2px 10px;border-radius:12px">'+esc(b.name)+'</strong></div>'
    + '<div style="margin-top:6px;color:#34495e">样本外：收益 '+pct(b.oos_return)+' · 夏普 '+b.oos_sharpe.toFixed(2)+' · 回撤 '+pct(b.oos_mdd)+'</div>'
    + '<div style="margin-top:6px;color:#34495e">技术面：<strong style="color:'+tc+'">'+esc(d.trend||'-')+'</strong> · '+esc(d.signal||'-')+'</div>'
    + extra
    + '<div style="margin-top:6px;color:#5a6a7a">'+esc(r.rationale)+'</div></div>';
}
function renderStockScreen(rep){
  var box = document.getElementById('ss-result');
  if(!rep || !Array.isArray(rep.top)){ box.innerHTML = '<span style="color:#c0392b">选股失败</span>'; return; }
  if(!rep.top.length){ box.innerHTML = '<div style="color:#c0392b">暂无可分析数据（已分析 '+rep.analyzed+'/'+rep.pool_size+'）。</div>'; return; }
  var head = '<div style="color:#5a6a7a;margin-bottom:10px">已分析 '+rep.analyzed+'/'+rep.pool_size+' · 跳过 '+(rep.skipped||[]).length+' · 生成于 '+esc(rep.generated)+'</div>';
  var gx = rep.gate_excluded || [];
  if (gx.length){
    var agg = {};
    gx.forEach(function(pair){ var reason = pair[1] || '未知'; agg[reason] = (agg[reason]||0) + 1; });
    var parts = Object.keys(agg).map(function(k){ return esc(k)+' '+agg[k]+' 只'; });
    head += '<div style="margin-bottom:10px;color:#8a6d3b;background:#fcf8e3;border-radius:6px;padding:6px 10px">基本面闸门排除 '+gx.length+' 只：'+parts.join(' · ')+'</div>';
  }
  var cards = rep.top.map(function(r,i){ return sCard(r,i+1); }).join('');
  var foot = '<div class="hint" style="margin-top:6px;color:#c0392b">'+esc(rep.disclaimer)+'</div>';
  box.innerHTML = head + cards + foot;
}

// ---- 质量筛选（排除法）----
function n1(x){ return (x==null || !isFinite(x)) ? '—' : Number(x).toFixed(1); }
function n2(x){ return (x==null || !isFinite(x)) ? '—' : Number(x).toFixed(2); }
function pctOf(x){ return (x==null || !isFinite(x)) ? '—' : (x*100).toFixed(0)+'%'; }
function yi(x){ return (x==null || !isFinite(x)) ? '—' : (x/1e8).toFixed(0)+'亿'; }

function qCard(p){
  // 刻意不渲染任何「评分」「信号」——后端也不返回这些字段。
  // 一旦这里出现一个总分，这份清单就会被读成买入名单。
  var pePct = p.pe_percentile;
  var peTxt = p.pe_ttm==null ? '—' : n2(p.pe_ttm);
  var pctTxt = pePct==null ? '（历史样本不足）' : '（自身历史 '+pctOf(pePct)+' 分位）';
  return '<div class="card" style="border-left:4px solid #7f8c8d">'
    + '<div style="display:flex;align-items:baseline;gap:10px;flex-wrap:wrap">'
    + '<span style="font-size:1.1rem;font-weight:600">'+esc(p.name)+'</span>'
    + '<span style="color:#7f8c8d">'+esc(p.code)+'</span>'
    + '<span style="margin-left:auto;color:#5a6a7a">市值 '+yi(p.market_cap)+'</span></div>'
    + '<div style="margin-top:8px;color:#34495e">'
    +   p.years+' 年年报 · ROE中位数 '+n1(p.roe_median)+'% · ROE连续≥15%：<strong>'+p.roe_streak+' 年</strong></div>'
    + '<div style="margin-top:6px;color:#34495e">'
    +   '净利5年CAGR '+n1(p.profit_cagr)+'% · 营收5年CAGR '+n1(p.revenue_cagr)+'%'
    +   (p.gross_margin==null ? '' : ' · 毛利率 '+n1(p.gross_margin)+'%')+'</div>'
    + '<div style="margin-top:6px;color:#34495e">PE(TTM) '+peTxt+' <span style="color:#5a6a7a">'+esc(pctTxt)+'</span></div>'
    + '<div style="margin-top:6px;color:#5a6a7a;font-size:.9rem">'+esc(p.note)+'</div></div>';
}

function renderQuality(rep){
  var box = document.getElementById('sq-result');
  if(!rep || !Array.isArray(rep.top)){ box.innerHTML = '<span style="color:#c0392b">筛选失败</span>'; return; }

  var head = '<div style="color:#5a6a7a;margin-bottom:10px">交易日 '+esc(rep.trade_date)
           + ' · 池 '+rep.pool_size+' 只 · 通过 '+rep.passed+' 只</div>';

  var cards = rep.top.length
    ? rep.top.map(qCard).join('')
    : '<div style="color:#c0392b">本轮无标的通过筛选。</div>';

  // 「排除了什么」必须和「筛出了什么」一样显眼 —— 否则读者无从判断这份清单可不可信
  var exc = '';
  if((rep.excluded||[]).length){
    exc = '<div class="card" style="border-left:4px solid #c0392b">'
        + '<div style="font-weight:600;color:#1a252f">排除明细</div>'
        + rep.excluded.map(function(e){
            return '<div style="margin-top:6px;color:#34495e"><strong>'+e[1]+' 只</strong> · '+esc(e[0])+'</div>';
          }).join('')
        + '</div>';
  }

  // 基础发生率：没有它，一份「优质股清单」天然会被读成「翻倍名单」。
  // 后端强制返回，前端强制显示 —— 两头都堵死。
  var br = rep.base_rate || {};
  var rates = '<div class="card" style="border-left:4px solid #b8860b;background:#fffbf0">'
    + '<div style="font-weight:600;color:#1a252f">'+esc(br.headline||'')+'</div>'
    + '<ul style="margin:8px 0 0 18px;padding:0;color:#34495e;line-height:1.7">'
    + (br.facts||[]).map(function(f){ return '<li>'+esc(f)+'</li>'; }).join('')
    + '</ul></div>';

  var foot = '<div class="hint" style="margin-top:6px;color:#c0392b">'+esc(rep.disclaimer||'')+'</div>';
  box.innerHTML = head + cards + exc + rates + foot;
}

document.getElementById('run-s-quality').addEventListener('click', function(){
  var btn = this, box = document.getElementById('sq-result');
  var codes = document.getElementById('sq-codes').value.trim();
  var topn = document.getElementById('sq-topn').value || 20;
  setBtn(btn, true, '筛选'); box.textContent = '筛选中…（首次需联网抓财报，请稍候）';
  var url = '/api/stock/screen?top_n=' + encodeURIComponent(topn)
          + (codes ? '&codes=' + encodeURIComponent(codes) : '');
  fetch(url)
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderQuality)
    .catch(function(e){ box.innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '筛选'); });
});

// ---- 归因分解 ----
function renderAttrib(a){
  var box = document.getElementById('sa-result');
  if(!a){ box.innerHTML = '<span style="color:#c0392b">归因失败</span>'; return; }

  var gain = (a.total_multiple!=null ? a.total_multiple : a.price_multiple) > 1;
  var accent = gain ? '#1a7f37' : '#c0392b';

  // 口径必须写在脸上：没有后复权数据时，绝不能把裸价格说成「总回报」。
  var headline;
  if(a.total_multiple!=null){
    headline = '<div style="font-size:1.25rem;font-weight:700;color:'+accent+'">总回报 '+n2(a.total_multiple)+' 倍'
             + '<span style="font-size:.85rem;font-weight:400;color:#5a6a7a">（含分红再投资）</span></div>'
             + '<div style="margin-top:6px;color:#34495e">裸价格 '+n2(a.price_multiple)+' 倍 · '
             + '分红再投资贡献 '+n2(a.dividend_multiple)+' 倍</div>';
  } else {
    headline = '<div style="font-size:1.25rem;font-weight:700;color:'+accent+'">裸价格 '+n2(a.price_multiple)+' 倍'
             + '<span style="font-size:.85rem;font-weight:400;color:#c0392b">（无后复权数据，<strong>不含分红</strong>）</span></div>';
  }

  // 亏损区间不给占比：ln(回报)<0 会让分母翻号，算出「盈利贡献 -67%、估值 +230%」这种
  // 读起来像「盈利增长害你亏钱」的数字。后端返回 null，前端就得用人话讲。
  var split;
  if(a.earnings_share!=null){
    var eS = a.earnings_share*100, vS = a.valuation_share*100;
    var barE = Math.max(0, Math.min(100, eS));
    split = '<div style="margin-top:12px;color:#34495e">'
          + '盈利增长 <strong>'+n2(a.earnings_multiple)+' 倍</strong>（占 '+eS.toFixed(0)+'%）'
          + ' × 估值'+(a.valuation_multiple>=1?'扩张':'收缩')+' <strong>'+n2(a.valuation_multiple)+' 倍</strong>'
          + '（占 '+vS.toFixed(0)+'%）</div>'
          + '<div style="margin-top:8px;height:14px;border-radius:7px;overflow:hidden;background:#e8ecef;display:flex">'
          + '<div style="width:'+barE+'%;background:#1a7f37" title="盈利增长"></div>'
          + '<div style="flex:1;background:#b8860b" title="估值 + 分红"></div></div>'
          + '<div style="margin-top:4px;color:#5a6a7a;font-size:.85rem">绿=盈利增长 · 金=估值与分红</div>'
          + (eS > 100 ? '<div style="margin-top:8px;color:#5a6a7a">盈利占比超过 100%，是因为估值收缩在拖后腿 —— 涨幅全靠盈利增长扛出来。</div>' : '');
  } else {
    split = '<div style="margin-top:12px;color:#34495e">'
          + '盈利增长 <strong>'+n2(a.earnings_multiple)+' 倍</strong>（正贡献），'
          + '但估值'+(a.valuation_multiple>=1?'扩张':'收缩')+'至 <strong>'+n2(a.valuation_multiple)+' 倍</strong>，'
          + (a.earnings_multiple>1 ? '把盈利增长吃光还倒贴。' : '进一步放大了亏损。')
          + '</div>'
          + '<div style="margin-top:6px;color:#5a6a7a">这段区间是亏损的。「各项占比」在亏损下会翻号误导（会算出「盈利贡献为负」这种荒谬结论），故不给出。</div>';
  }

  var meta = '<div style="margin-top:12px;color:#5a6a7a">'
    + esc(a.start_date)+' → '+esc(a.end_date)+'（'+n1(a.years)+' 年）· 年化 '+n1(a.annualized)+'%'
    + ' · 起点PE '+n2(a.start_pe)+' → 终点PE '+n2(a.end_pe)
    + (a.start_pe_percentile!=null ? ' · 起点处自身历史 '+pctOf(a.start_pe_percentile)+' 分位' : '')
    + '</div>';

  var cav = a.caveat
    ? '<div class="card" style="border-left:4px solid #b8860b;background:#fffbf0;margin-top:12px">'
      + a.caveat.split('\n').map(function(c){ return '<div style="color:#34495e;margin-top:4px">⚠️ '+esc(c)+'</div>'; }).join('')
      + '</div>'
    : '';

  box.innerHTML = '<div class="card" style="border-left:4px solid '+accent+'">'
    + headline + split + meta + '</div>' + cav;
}

document.getElementById('run-s-attrib').addEventListener('click', function(){
  var btn = this, box = document.getElementById('sa-result');
  var code = document.getElementById('sa-code').value.trim();
  if(!code){ box.innerHTML = '<span style="color:#c0392b">请先填股票代码</span>'; return; }
  var start = document.getElementById('sa-start').value;
  setBtn(btn, true, '分解'); box.textContent = '分解中…（首次需联网抓估值历史，请稍候）';
  fetch('/api/stock/attribution?code=' + encodeURIComponent(code) + (start ? '&start='+encodeURIComponent(start) : ''))
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderAttrib)
    .catch(function(e){ box.innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '分解'); });
});

// 股回测参数组（复用 ROW_FIELDS）
var sbStrat = document.getElementById('sb-strat');
function buildSbParams(){
  var holder = document.getElementById('sb-params'); holder.innerHTML='';
  ROW_FIELDS[sbStrat.value].forEach(function(f){
    holder.insertAdjacentHTML('beforeend', '<div class="field"><label>'+f[1]+'</label><input data-k="'+f[0]+'" value="'+f[2]+'"/></div>');
  });
}
sbStrat.addEventListener('change', buildSbParams); buildSbParams();
attachStockCombobox(document.getElementById('sd-code'));
attachStockCombobox(document.getElementById('sb-code'));
attachStockCombobox(document.getElementById('s-sync-code'));
attachStockCombobox(document.getElementById('sa-code'));

// 股票数据同步（复用 /api/stock/sync，响应结构同基金 SyncOutcome）
document.getElementById('s-sync-all').addEventListener('click', function(){
  doSyncTo('/api/stock/sync', 's-sync-result', '无可同步的股票（缓存为空）', {}, this);
});
document.getElementById('s-sync-one').addEventListener('click', function(){
  var c = document.getElementById('s-sync-code').value.trim();
  if(!c){ document.getElementById('s-sync-result').innerHTML = '<span style="color:#c0392b">请先填股票代码</span>'; return; }
  doSyncTo('/api/stock/sync', 's-sync-result', '无可同步的股票（缓存为空）', {code:c}, this);
});

['sd','sb'].forEach(function(prefix){
  document.getElementById(prefix+'-market').addEventListener('change', function(){updateStockMarket(prefix);});
  updateStockMarket(prefix);
});
document.getElementById('stock-shortcuts').addEventListener('click', function(event){
  var button = event.target.closest('[data-stock-code]');
  if(!button || document.getElementById('run-s-diagnose').disabled) return;
  document.getElementById('sd-code').value = button.dataset.stockCode;
  document.getElementById('run-s-diagnose').click();
});
document.getElementById('run-s-diagnose').addEventListener('click', function(){
  var btn = this, code = document.getElementById('sd-code').value.trim();
  if(!code){ document.getElementById('sd-result').innerHTML = '<span style="color:#c0392b">请先填股票代码</span>'; return; }
  setBtn(btn, true, '诊断'); document.getElementById('sd-result').textContent = '诊断中…';
  var marketSelect = document.getElementById('sd-market'); marketSelect.disabled = true;
  fetch('/api/stock/diagnose?code=' + encodeURIComponent(code) + '&market=' + encodeURIComponent(marketSelect.value))
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderStockDiag)
    .catch(function(e){ document.getElementById('sd-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '诊断'); marketSelect.disabled = false; });
});
document.getElementById('run-s-backtest').addEventListener('click', function(){
  var btn = this, code = document.getElementById('sb-code').value.trim();
  if(!code){ document.getElementById('sb-result').innerHTML = '<span style="color:#c0392b">请先填股票代码</span>'; return; }
  var qs = new URLSearchParams({ code: code, start: document.getElementById('sb-start').value, end: document.getElementById('sb-end').value, strategy: sbStrat.value, initial_cash: document.getElementById('sb-cash').value || '0' });
  var marketSelect = document.getElementById('sb-market'); qs.set('market', marketSelect.value); marketSelect.disabled = true;
  document.querySelectorAll('#sb-params input').forEach(function(inp){ var v = inp.value.trim(); if(v!=='') qs.append(inp.getAttribute('data-k'), v); });
  setBtn(btn, true, '回测'); document.getElementById('sb-result').textContent = '回测中…';
  fetch('/api/stock/run?' + qs.toString())
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderStockRun)
    .catch(function(e){ document.getElementById('sb-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '回测'); marketSelect.disabled = false; });
});
document.getElementById('run-s-screen').addEventListener('click', function(){
  var btn = this, topn = document.getElementById('ss-topn').value.trim();
  var qs = new URLSearchParams(); if(topn) qs.append('top_n', topn);
  setBtn(btn, true, '选股'); document.getElementById('ss-result').textContent = '分析中…（首次联网抓取，请稍候）';
  fetch('/api/stock/recommend?' + qs.toString())
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderStockScreen)
    .catch(function(e){ document.getElementById('ss-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '选股'); });
});

// ===== 盘中异动 =====
function rtPct(v){ return (v>=0?'+':'') + (v*100).toFixed(2) + '%'; }
function rtColor(v){ return v>=0 ? '#c0392b' : '#27ae60'; }  // A股惯例：红涨绿跌

function rtDiv(d){
  if(d==='retail_chasing')   return '<span title="涨但主力净流出" style="color:#e67e22">⚠ 散户抬轿</span>';
  if(d==='main_accumulating')return '<span title="跌但主力净流入" style="color:#2980b9">⚠ 主力吸筹</span>';
  if(d==='unknown')          return '<span title="数据源限流，未取到资金流" style="color:#95a5a6">资金流N/A</span>';
  return '';
}

function renderRealtime(r){
  var el = document.getElementById('rt-result');
  var boards = r.limit_boards || [];
  var ups = boards.filter(function(b){return b.direction==='up';});
  var downs = boards.filter(function(b){return b.direction==='down';});
  function boardBox(rows,title,color){
    if(!rows.length) return '';
    return '<div style="margin:0 0 10px;padding:10px 12px;border:1px solid '+color+';border-radius:8px">'
      + '<strong style="color:'+color+'">'+title+'（'+rows.length+'）</strong><div style="margin-top:6px">'
      + rows.map(function(b){return '<span style="display:inline-block;margin:3px 12px 3px 0"><strong>'+esc(b.code)+' '+esc(b.name)+'</strong> '+Number(b.price).toFixed(2)+'</span>';}).join('')
      + '</div></div>';
  }
  var boardHtml = boardBox(ups,'🔴 当日触及涨停','#c0392b') + boardBox(downs,'🟢 当日触及跌停','#27ae60');
  var watched = rtWatchCodes();
  var watchedRows = (r.movers||[]).filter(function(m){ return watched.indexOf(String(m.code))>=0; });
  var watchSummary = watched.length
    ? '<div class="hint" style="margin-bottom:8px">自选监控：<strong>'+esc(watched.join('、'))+'</strong>；本次明确买卖信号 <strong>'+watchedRows.length+'</strong> 条。</div>'
    : '';
  if(!r.movers || !r.movers.length){
    el.innerHTML = boardHtml + watchSummary + '<div class="hint">' + esc(r.day) + ' 无异动信号。'
      + '（守护未运行、当日非交易日、或确实没有触发的股票都会是这个结果）</div>';
    return;
  }
  // 单元格 padding 走内联样式：本页既有表格都是这个写法（见 renderEvidence 等）
  var TH = 'padding:6px 10px;white-space:nowrap';
  var TD = 'padding:6px 10px;white-space:nowrap';
  var TDR = TD + ';text-align:right';
  var h = '<table style="margin-top:6px;border-collapse:collapse;width:100%;font-size:.92rem">'
        + '<thead><tr style="color:#7f8c8d;text-align:left;border-bottom:1px solid #e5e7eb">'
        + '<th style="'+TH+'">时间</th><th style="'+TH+'">代码</th><th style="'+TH+'">名称</th>'
        + '<th style="'+TH+';text-align:right">触发涨跌</th><th style="'+TH+';text-align:right">触发价</th>'
        + '<th style="'+TH+';text-align:right">量能</th><th style="'+TH+';text-align:right">主力占比</th>'
        + '<th style="'+TH+'">买卖信号</th><th style="'+TH+'">背离</th><th style="'+TH+'">视角</th>'
        + '<th style="'+TH+';text-align:right">至收盘</th><th style="'+TH+'">已推送</th>'
        + '</tr></thead><tbody>';
  r.movers.forEach(function(m){
    var flow = (m.main_net_pct===null||m.main_net_pct===undefined)
      ? '<span style="color:#95a5a6">—</span>'
      : '<span style="color:'+rtColor(m.main_net_pct)+'">'+rtPct(m.main_net_pct)+'</span>';
    // 「没数据」≠「零收益」—— 缺失必须显示成 —，不能渲染成 0.00%
    var ret = (m.close_ret===null||m.close_ret===undefined)
      ? '<span style="color:#95a5a6" title="日线尚未同步或当日停牌">未知</span>'
      : '<span style="color:'+rtColor(m.close_ret)+'">'+rtPct(m.close_ret)+'</span>';
    h += '<tr style="border-bottom:1px solid #f1f2f4">'
      + '<td style="'+TD+'">'+esc((m.ts||'').slice(11,16))+'</td>'
      + '<td style="'+TD+'">'+esc(m.code)+'</td>'
      + '<td style="'+TD+'">'+esc(m.name)+'</td>'
      + '<td style="'+TDR+';color:'+rtColor(m.jump_pct)+'">'+rtPct(m.jump_pct)+'</td>'
      + '<td style="'+TDR+'">'+Number(m.trigger_price).toFixed(2)+'</td>'
      + '<td style="'+TDR+'">'+Number(m.vol_surge_x).toFixed(1)+'×</td>'
      + '<td style="'+TDR+'">'+flow+'</td>'
      + '<td style="'+TD+';color:'+sSignalColor(actionText(m.action))+'">'+esc(actionText(m.action))+'</td>'
      + '<td style="'+TD+'">'+rtDiv(m.divergence)+'</td>'
      + '<td style="'+TD+'">'+(m.horizon_tag==='long'?'长线':'短线')+'</td>'
      + '<td style="'+TDR+'">'+ret+'</td>'
      + '<td style="'+TD+';text-align:center">'+(m.pushed?'✓':'')+'</td>'
      + '</tr>';
  });
  h += '</tbody></table>';

  // 胜率：只统计有结局的样本，且必须标注样本量 —— 否则 2/3 会被读成 67% 胜率
  var known = r.movers.filter(function(m){ return m.close_ret!==null && m.close_ret!==undefined; });
  if(known.length){
    var win = known.filter(function(m){ return m.close_ret>0; }).length;
    var avg = known.reduce(function(a,m){ return a+m.close_ret; },0)/known.length;
    h += '<div class="hint" style="margin-top:10px">信号后至收盘：<strong>'+win+'/'+known.length
      + '</strong> 上涨，均值 <strong style="color:'+rtColor(avg)+'">'+rtPct(avg)+'</strong>'
      + '（样本 '+known.length+' 条，<strong>尚不足以证明有效性</strong>；需数百至上千条才谈得上统计检验）</div>';
  }
  h += '<div class="hint" style="margin-top:6px">'+esc(r.disclaimer||'')+'</div>';
  el.innerHTML = boardHtml + watchSummary + h;
}

function rtWatchCodes(){ return document.getElementById('rt-watch-codes').value.split(',').map(function(x){return x.trim();}).filter(function(x){return x;}); }
function loadRealtimeWatch(){
  fetch('/api/push/config').then(function(r){ if(!r.ok) throw new Error('读取监控配置失败'); return r.json(); }).then(function(c){
    var codes=(c.realtime_watch_stocks||[]); document.getElementById('rt-watch-codes').value=codes.join(',');
    document.getElementById('rt-watch-status').textContent=codes.length ? ('正在监控：'+codes.join('、')+'；出现强买卖异动时将按推送设置发送。') : '未设置自选监控；全市场异动仍会展示。';
  }).catch(function(){ document.getElementById('rt-watch-status').textContent='登录后可保存自选监控。'; });
}
document.getElementById('rt-watch-save').addEventListener('click', function(){
  var btn=this, codes=rtWatchCodes(), status=document.getElementById('rt-watch-status'); btn.disabled=true; status.textContent='保存中…';
  fetch('/api/push/config').then(function(r){ if(!r.ok) throw new Error('读取配置失败'); return r.json(); }).then(function(c){
    c.realtime_watch_stocks=codes;
    return fetch('/api/push/config',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(c)});
  }).then(function(r){ if(!r.ok) return r.text().then(function(x){throw new Error(x);}); return r.json(); }).then(function(){
    status.textContent=codes.length ? ('已保存，正在监控：'+codes.join('、')) : '已清空自选监控；全市场异动仍会展示。';
  }).catch(function(e){ status.textContent='保存失败：'+String(e.message||e); }).finally(function(){btn.disabled=false;});
});
loadRealtimeWatch();

// ===== AI 股票 / 基金分析 =====
function aiConfigValue(){ return {enabled:document.getElementById('ai-enabled').value==='true',base_url:document.getElementById('ai-base-url').value.trim(),model:document.getElementById('ai-model').value.trim(),api_key:document.getElementById('ai-key').value.trim(),system_prompt:document.getElementById('ai-prompt').value.trim()}; }
function aiErrorText(v){ var d=document.createElement('div');d.innerHTML=String(v||'');return (d.textContent||d.innerText||String(v||'')).replace(/^回测失败\s*/,'').trim(); }
function loadAiConfig(){
  fetch('/api/ai/config').then(function(r){if(!r.ok) throw new Error('读取配置失败');return r.json();}).then(function(c){
    document.getElementById('ai-enabled').value=c.enabled?'true':'false'; document.getElementById('ai-base-url').value=c.base_url||'https://api.deepseek.com'; document.getElementById('ai-model').value=c.model||'deepseek-v4-flash'; document.getElementById('ai-key').value=c.api_key||''; document.getElementById('ai-prompt').value=c.system_prompt||'';
  }).catch(function(e){document.getElementById('ai-config-msg').textContent=String(e.message||e);});
}
document.getElementById('ai-load').addEventListener('click',loadAiConfig);
document.getElementById('ai-save').addEventListener('click',function(){var b=this,m=document.getElementById('ai-config-msg');b.disabled=true;m.textContent='保存中…';fetch('/api/ai/config',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(aiConfigValue())}).then(function(r){if(!r.ok)return r.text().then(function(x){throw new Error(aiErrorText(x))});return r.json();}).then(function(){m.textContent='模型配置已保存。';}).catch(function(e){m.textContent='保存失败：'+String(e.message||e);}).finally(function(){b.disabled=false;});});
document.getElementById('ai-run').addEventListener('click',function(){var b=this,code=document.getElementById('ai-code').value.trim(),asset=document.getElementById('ai-asset').value,out=document.getElementById('ai-result'),tbtn=document.getElementById('ai-ticket-btn');tbtn.style.display='none';tbtn.onclick=null;if(!code){out.textContent='请先输入代码。';return;}b.disabled=true;out.textContent='正在生成本地指标并请求模型…';fetch('/api/ai/analyze',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({asset_type:asset,code:code})}).then(function(r){if(!r.ok)return r.text().then(function(x){throw new Error(aiErrorText(x))});return r.json();}).then(function(d){out.textContent='模型：'+(d.model||'')+'\n\n'+(d.analysis||'');if(asset==='stock' && /^\d{6}$/.test(code)){tbtn.style.display='';tbtn.onclick=function(){openTicketModal({code:code,name:'',side:'buy',reason:'AI 分析',aiNote:clipChars(d.analysis||'',8000)});};}}).catch(function(e){out.textContent='分析失败：'+String(e.message||e);}).finally(function(){b.disabled=false;});});
document.getElementById('ai-optimize-prompt').addEventListener('click',function(){var b=this,d=document.getElementById('ai-prompt-draft').value.trim(),out=document.getElementById('ai-prompt-result');if(!d){out.style.display='block';out.textContent='请先填写提示词需求。';return;}b.disabled=true;out.style.display='block';out.textContent='正在用 DeepSeek 优化提示词…';fetch('/api/ai/optimize-prompt',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({prompt:d})}).then(function(r){if(!r.ok)return r.text().then(function(x){throw new Error(aiErrorText(x))});return r.json();}).then(function(x){out.textContent=x.prompt||'';document.getElementById('ai-use-prompt').disabled=!x.prompt;}).catch(function(e){out.textContent='优化失败：'+String(e.message||e);}).finally(function(){b.disabled=false;});});
document.getElementById('ai-use-prompt').addEventListener('click',function(){var v=document.getElementById('ai-prompt-result').textContent;if(v){document.getElementById('ai-prompt').value=v;document.getElementById('ai-config-msg').textContent='已写入系统提示词，点击“保存配置”后生效。';}});
loadAiConfig();

document.getElementById('run-s-realtime').addEventListener('click', function(){
  var btn = this, day = document.getElementById('rt-day').value.trim();
  var qs = new URLSearchParams(); if(day) qs.append('day', day);
  setBtn(btn, true, '查看');
  document.getElementById('rt-result').textContent = '读取中…';
  fetch('/api/stock/realtime/movers?' + qs.toString())
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(renderRealtime)
    .catch(function(e){ document.getElementById('rt-result').innerHTML = '<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ setBtn(btn, false, '查看'); });
});

// ===== 推送配置 =====
function puNum(id){ var v=document.getElementById(id).value.trim(); return v===''?null:Number(v); }
function puCsv(id){ return document.getElementById(id).value.split(',').map(function(s){return s.trim();}).filter(function(s){return s;}); }
function puRowVal(d, sel){ var v=d.querySelector(sel).value.trim(); return v===''?0:Number(v); }

function puRow(container, comboFn, code, amount, profit){
  var d=document.createElement('div'); d.className='crow';
  d.innerHTML='<div class="row">'
    +'<div class="field"><label>代码</label><input class="pu-code" placeholder="如 161725 / 600519"/></div>'
    +'<div class="field"><label>持有金额</label><input type="number" class="pu-amt" placeholder="选填"/></div>'
    +'<div class="field"><label>持有收益</label><input type="number" class="pu-pft" placeholder="选填"/></div>'
    +'<button class="small del">删除</button></div>';
  container.appendChild(d);
  d.querySelector('.pu-code').value = code||'';
  if(amount) d.querySelector('.pu-amt').value = amount;
  if(profit) d.querySelector('.pu-pft').value = profit;
  d.querySelector('.del').addEventListener('click', function(){ d.remove(); });
  comboFn(d.querySelector('.pu-code'));
}
function puFundRow(code,amount,profit){ puRow(document.getElementById('pu-fund-rows'), attachCombobox, code,amount,profit); }
function puStockRow(code,amount,profit){ puRow(document.getElementById('pu-stock-rows'), attachStockCombobox, code,amount,profit); }

function collectPushConfig(){
  var holdings=[], stocks=[];
  document.querySelectorAll('#pu-fund-rows .crow').forEach(function(d){
    var c=d.querySelector('.pu-code').value.trim(); if(!c) return;
    holdings.push({code:c, amount:puRowVal(d,'.pu-amt'), profit:puRowVal(d,'.pu-pft')});
  });
  document.querySelectorAll('#pu-stock-rows .crow').forEach(function(d){
    var c=d.querySelector('.pu-code').value.trim(); if(!c) return;
    stocks.push({code:c, amount:puRowVal(d,'.pu-amt'), profit:puRowVal(d,'.pu-pft')});
  });
  var portfolio={};
  var t=puNum('pu-total'); if(t!=null) portfolio.total_amount=t;
  var pf2=puNum('pu-profit'); if(pf2!=null) portfolio.total_profit=pf2;
  var cu=puNum('pu-cum'); if(cu!=null) portfolio.cumulative_profit=cu;
  // 代码留空 → screen 为 null，推送里不出现该章节（后端 Option<ScreenCfg>）
  var scodes = puCsv('pu-screen-codes');
  var screen = scodes.length
    ? { codes: scodes, top_n: Number(document.getElementById('pu-screen-topn').value) || 10 }
    : null;
  return {
    schedule:{ cron:document.getElementById('pu-cron').value.trim(), only_on_new_data: document.getElementById('pu-onlynew').value==='true' },
    channel:{ kind:document.getElementById('pu-kind').value, webhook:document.getElementById('pu-webhook').value.trim(), secret:document.getElementById('pu-secret').value.trim(), keyword:document.getElementById('pu-keyword').value.trim(), cache_dir:'.cache' },
    portfolio: portfolio,
    screen: screen,
    holdings: holdings,
    diagnose: puCsv('pu-diag-fund'),
    stocks: stocks,
    diagnose_stocks: puCsv('pu-diag-stock')
    ,realtime_watch_stocks: puCsv('pu-rt-watch')
  };
}
function loadPushConfig(){
  fetch('/api/push/config').then(function(r){return r.json();}).then(function(c){
    document.getElementById('pu-kind').value = (c.channel&&c.channel.kind)||'feishu';
    document.getElementById('pu-webhook').value = (c.channel&&c.channel.webhook)||'';
    document.getElementById('pu-secret').value = (c.channel&&c.channel.secret)||'';
    document.getElementById('pu-keyword').value = (c.channel&&c.channel.keyword)||'';
    document.getElementById('pu-cron').value = (c.schedule&&c.schedule.cron)||'0 30 8 * * *';
    document.getElementById('pu-onlynew').value = (c.schedule&&c.schedule.only_on_new_data===false)?'false':'true';
    var p=c.portfolio||{};
    document.getElementById('pu-total').value = p.total_amount!=null?p.total_amount:'';
    document.getElementById('pu-profit').value = p.total_profit!=null?p.total_profit:'';
    document.getElementById('pu-cum').value = p.cumulative_profit!=null?p.cumulative_profit:'';
    document.getElementById('pu-fund-rows').innerHTML='';
    (c.holdings||[]).forEach(function(h){ puFundRow(h.code,h.amount,h.profit); });
    if(!(c.holdings||[]).length) puFundRow();
    document.getElementById('pu-stock-rows').innerHTML='';
    (c.stocks||[]).forEach(function(h){ puStockRow(h.code,h.amount,h.profit); });
    if(!(c.stocks||[]).length) puStockRow();
    document.getElementById('pu-diag-fund').value = (c.diagnose||[]).join(',');
    document.getElementById('pu-diag-stock').value = (c.diagnose_stocks||[]).join(',');
    document.getElementById('pu-rt-watch').value = (c.realtime_watch_stocks||[]).join(',');
    var sc = c.screen || {};
    document.getElementById('pu-screen-codes').value = (sc.codes||[]).join(',');
    document.getElementById('pu-screen-topn').value = sc.top_n!=null ? sc.top_n : 10;
  }).catch(function(){ puFundRow(); puStockRow(); });
}
function puPost(url, okMsg, btn, onOk){
  var msg=document.getElementById('pu-msg'); var t=btn.textContent; btn.disabled=true; msg.textContent='处理中…';
  fetch(url,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(collectPushConfig())})
    .then(function(res){ if(!res.ok) return res.text().then(function(x){ throw new Error(x); }); return res.json(); })
    .then(function(d){ if(onOk) onOk(d); else msg.innerHTML='<span style="color:#1a7f37">'+esc(okMsg)+'</span>'; })
    .catch(function(e){ msg.innerHTML='<span style="color:#c0392b">'+esc(String(e.message||e))+'</span>'; })
    .finally(function(){ btn.disabled=false; btn.textContent=t; });
}
document.getElementById('pu-add-fund').addEventListener('click', function(){ puFundRow(); });
document.getElementById('pu-add-stock').addEventListener('click', function(){ puStockRow(); });
document.getElementById('pu-load').addEventListener('click', function(){ loadPushConfig(); loadPushStatus(); });
document.getElementById('pu-save').addEventListener('click', function(){ puPost('/api/push/config', '已保存到数据库', this, function(){ document.getElementById('pu-msg').innerHTML='<span style="color:#1a7f37">已保存到数据库</span>'; loadPushStatus(); }); });
document.getElementById('pu-preview').addEventListener('click', function(){
  var box=document.getElementById('pu-preview-box'), msg=document.getElementById('pu-msg');
  msg.textContent='组装预览中…（首次联网抓取，请稍候）';
  puPost('/api/push/preview', '', this, function(d){
    box.style.display='block'; box.textContent=d.markdown||'(空)';
    msg.innerHTML = d.has_new ? '<span style="color:#1a7f37">检测到新数据</span>' : '<span style="color:#7f8c8d">无新数据（定时任务默认会跳过本次）</span>';
  });
});
document.getElementById('pu-test').addEventListener('click', function(){
  var msg=document.getElementById('pu-msg');
  msg.textContent='推送中…';
  puPost('/api/push/test', '', this, function(d){
    msg.innerHTML = d.ok ? '<span style="color:#1a7f37">推送成功</span>' : '<span style="color:#c0392b">推送失败：'+esc(d.error||'')+'</span>';
  });
});
// ===== 推送状态：把「为什么没推送」直接摆出来 =====
//
// 真实踩过的坑：推送守护是独立进程（compose 里是可选 profile）。它没启动时，
// 改 cron、点保存、看到「已保存」—— 一切都像正常，但根本没有进程在读配置。
// 用户只会以为是「cron 不生效」，而实际上连读配置的人都没有。
function renderPushStatus(s){
  var box = document.getElementById('pu-status');
  if(!s){ box.innerHTML = ''; return; }

  var head;
  if(s.daemon_alive){
    var t = s.last_beat ? new Date(s.last_beat).toLocaleTimeString('zh-CN') : '-';
    head = '<div style="padding:10px 12px;border-radius:8px;background:#eef7f0;border-left:4px solid #1a7f37;color:#1a5c2a">'
      + '<strong>✓ 推送守护运行中</strong><span style="color:#5a6a7a"> · 最近心跳 '+esc(t)+'</span>'
      + (s.next_fire ? '<div style="margin-top:4px;color:#34495e">下次触发：<strong>'
          + esc(new Date(s.next_fire).toLocaleString('zh-CN')) + '</strong>（cron <code>'+esc(s.cron||'')+'</code>）</div>' : '')
      + '</div>';
  } else {
    head = '<div style="padding:10px 12px;border-radius:8px;background:#fdecea;border-left:4px solid #c0392b;color:#8a2418">'
      + '<strong>✗ 推送守护未运行 —— 无论 cron 怎么改，都不会推送</strong>'
      + '<div style="margin-top:6px;color:#5a3028">它是独立进程（可选容器）。配置能存下来，但没有进程去读它。启动：</div>'
      + '<pre style="margin-top:6px;padding:8px;background:#fff;border-radius:6px;overflow-x:auto;color:#34495e">'
      + 'docker compose -f docker-compose.prod.yml --profile push up -d</pre>'
      + '</div>';
  }

  // 守护活着，但仍有别的静默拦截点（webhook 空 / 仅有新数据时推）
  var others = (s.blockers||[]).filter(function(b){ return b.indexOf('守护进程未运行') < 0; });
  var extra = others.length
    ? '<div style="margin-top:8px;padding:10px 12px;border-radius:8px;background:#fffbf0;border-left:4px solid #b8860b;color:#5a4a1a">'
      + '<strong>还有这些会让推送不发出：</strong><ul style="margin:6px 0 0 18px;line-height:1.7">'
      + others.map(function(b){ return '<li>'+esc(b)+'</li>'; }).join('')
      + '</ul></div>'
    : '';

  box.innerHTML = head + extra;
}
function loadPushStatus(){
  fetch('/api/push/status')
    .then(function(r){ return r.ok ? r.json() : null; })
    .then(renderPushStatus)
    .catch(function(){ document.getElementById('pu-status').innerHTML = ''; });
}

loadPushConfig();
loadPushStatus();

// ---- 手动工单弹窗（4c：股诊断 / AI 分析结果一键生成工单，同一闸门、幂等） ----
var TICKET_REQUEST_ID = null;
var TICKET_STATE = null;
// 本框已生成工单(ticketed / duplicate):保持提交禁用、下单字段只读,重新打开弹窗才解除(终审 M6)
var TICKET_DONE = false;

// 按码点截断(服务端按字符数校验;String.prototype.slice 按 UTF-16 码元,会切开代理对)
function clipChars(s, n){
  return Array.from(String(s)).slice(0, n).join('');
}

function setTicketLocked(locked){
  document.getElementById('tk-side-buy').disabled = locked;
  document.getElementById('tk-side-sell').disabled = locked;
  document.getElementById('tk-amount').readOnly = locked;
  document.getElementById('tk-qty').readOnly = locked;
  document.getElementById('tk-submit').disabled = locked;
}

function newRequestId(){
  return (window.crypto && crypto.randomUUID) ? crypto.randomUUID() : (Date.now().toString(36) + '-' + Math.random().toString(36).slice(2));
}

function toggleTicketSideFields(){
  var isSell = document.getElementById('tk-side-sell').checked;
  document.getElementById('tk-amount-field').style.display = isSell ? 'none' : '';
  document.getElementById('tk-qty-field').style.display = isSell ? '' : 'none';
}

function openTicketModal(opts){
  opts = opts || {};
  TICKET_REQUEST_ID = newRequestId();
  TICKET_STATE = { code: opts.code || '', name: opts.name || '', aiNote: opts.aiNote ? clipChars(opts.aiNote, 8000) : null };
  TICKET_DONE = false;
  document.getElementById('tk-code').value = opts.code || '';
  document.getElementById('tk-name').value = opts.name || '';
  document.getElementById('tk-side-buy').checked = opts.side !== 'sell';
  document.getElementById('tk-side-sell').checked = opts.side === 'sell';
  document.getElementById('tk-amount').value = '';
  document.getElementById('tk-qty').value = '';
  document.getElementById('tk-reason').value = clipChars(opts.reason || '', 500);
  var aiWrap = document.getElementById('tk-ainote-wrap');
  var aiPre = document.getElementById('tk-ainote');
  var aiToggle = document.getElementById('tk-ainote-toggle');
  if (opts.aiNote) {
    aiPre.textContent = TICKET_STATE.aiNote;
    aiPre.style.display = 'none';
    aiToggle.textContent = '展开 AI 说明 ▾';
    aiWrap.style.display = '';
  } else {
    aiPre.textContent = '';
    aiWrap.style.display = 'none';
  }
  document.getElementById('tk-msg').innerHTML = '';
  setTicketLocked(false);
  toggleTicketSideFields();
  document.getElementById('ticket-modal').style.display = 'flex';
}

function closeTicketModal(){ document.getElementById('ticket-modal').style.display = 'none'; }

// 授权中间件 403（`{error:"expired"|"license_required"}`）→ 中文提示
var TICKET_LICENSE_ERR = { expired: '授权已过期，请在主页续期', license_required: '未激活授权，请在主页输入授权码' };

function submitTicket(){
  if (TICKET_DONE) return;
  var rid = TICKET_REQUEST_ID;
  var btn = document.getElementById('tk-submit');
  var msg = document.getElementById('tk-msg');
  var reason = document.getElementById('tk-reason').value.trim();
  if (!reason) { msg.innerHTML = '<span style="color:#c0392b">请填写下单理由</span>'; return; }
  var side = document.getElementById('tk-side-sell').checked ? 'sell' : 'buy';
  var amount = null, qty = null;
  if (side === 'buy') {
    var av = document.getElementById('tk-amount').value.trim();
    if (av !== '') {
      amount = Number(av);
      if (!(isFinite(amount) && amount > 0)) { msg.innerHTML = '<span style="color:#c0392b">买入金额须为正数</span>'; return; }
    }
  } else {
    var qv = document.getElementById('tk-qty').value.trim();
    if (qv !== '') {
      qty = Number(qv);
      if (!(Number.isInteger(qty) && qty > 0)) { msg.innerHTML = '<span style="color:#c0392b">卖出股数须为正整数</span>'; return; }
    }
  }
  var body = {
    request_id: TICKET_REQUEST_ID,
    code: TICKET_STATE.code,
    name: TICKET_STATE.name || null,
    side: side,
    amount: amount,
    qty: qty,
    reason: reason,
    ai_note: TICKET_STATE.aiNote || null
  };
  btn.disabled = true;
  msg.textContent = '提交中…';
  fetch('/api/trade/manual', { method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify(body) })
    .then(function(r){
      return r.json().catch(function(){ return {}; }).then(function(j){ return { status: r.status, ok: r.ok, data: j }; });
    })
    .then(function(res){
      if (rid !== TICKET_REQUEST_ID) return; // 弹窗已重新打开,旧响应作废
      if (res.ok && res.data && (res.data.result === 'ticketed' || res.data.result === 'duplicate')) {
        TICKET_DONE = true;
        setTicketLocked(true);
        var text = res.data.result === 'duplicate' ? '工单已生成（重复提交）' : '已生成工单';
        msg.innerHTML = '<span style="color:#2c6e49">'+esc(text)+'</span> · <a href="/trade#pending">去交易页确认</a>';
        return;
      }
      var text;
      if (res.status === 409 && res.data && res.data.code === 'rejected') {
        text = res.data.error || '被拦截';
      } else if (res.status === 400) {
        text = (res.data && res.data.error) || '请求有误';
      } else if (res.status === 401 || res.status === 403) {
        var e = res.data && res.data.error;
        text = TICKET_LICENSE_ERR[e] || ('生成失败（'+res.status+'）');
      } else {
        text = '生成失败（'+res.status+'）';
      }
      msg.innerHTML = '<span style="color:#c0392b">'+esc(text)+'</span>';
    })
    .catch(function(e){
      if (rid !== TICKET_REQUEST_ID) return;
      msg.innerHTML = '<span style="color:#c0392b">'+esc('请求失败：'+String((e&&e.message)||e))+'</span>';
    })
    .finally(function(){ if (rid === TICKET_REQUEST_ID && !TICKET_DONE) btn.disabled = false; });
}

document.getElementById('tk-side-buy').addEventListener('change', toggleTicketSideFields);
document.getElementById('tk-side-sell').addEventListener('change', toggleTicketSideFields);
document.getElementById('tk-ainote-toggle').addEventListener('click', function(){
  var pre = document.getElementById('tk-ainote');
  var open = pre.style.display !== 'none';
  pre.style.display = open ? 'none' : '';
  this.textContent = open ? '展开 AI 说明 ▾' : '收起 AI 说明 ▴';
});
document.getElementById('tk-cancel').addEventListener('click', closeTicketModal);
document.getElementById('tk-submit').addEventListener('click', submitTicket);
</script>
</body>
</html>
"##;

pub async fn login_html_handler() -> axum::response::Html<&'static str> {
    axum::response::Html(LOGIN_HTML)
}

pub const LOGIN_HTML: &str = r##"<!doctype html>
<html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>xlh · 登录</title>
<style>
 body{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;display:flex;min-height:100vh;align-items:center;justify-content:center}
 .card{background:#1e293b;padding:32px;border-radius:12px;width:320px;box-shadow:0 8px 30px rgba(0,0,0,.4)}
 h1{font-size:20px;margin:0 0 16px} input{width:100%;box-sizing:border-box;margin:6px 0;padding:10px;border-radius:8px;border:1px solid #334155;background:#0f172a;color:#e2e8f0}
 button{width:100%;padding:10px;margin-top:10px;border:0;border-radius:8px;background:#3b82f6;color:#fff;font-weight:600;cursor:pointer}
 .tab{display:flex;gap:8px;margin-bottom:12px} .tab button{background:#334155} .tab button.on{background:#3b82f6}
 .msg{min-height:18px;font-size:13px;color:#f87171;margin-top:8px}
</style></head><body>
<a href="/help" target="_blank" style="position:fixed;top:14px;right:18px;color:#93c5fd;font-size:14px;text-decoration:none">使用帮助</a>
<div class="card">
  <div class="tab"><button id="tlogin" class="on" onclick="mode('login')">登录</button><button id="treg" onclick="mode('register')">注册</button></div>
  <h1 id="title">登录</h1>
  <input id="u" placeholder="用户名（3-32 位字母数字）" autocomplete="username">
  <input id="p" type="password" placeholder="密码（≥6 位）" autocomplete="current-password">
  <button onclick="submit()">提交</button>
  <div class="msg" id="msg"></div>
</div>
<script>
let M='login';
function mode(m){M=m;document.getElementById('tlogin').className=m=='login'?'on':'';document.getElementById('treg').className=m=='register'?'on':'';document.getElementById('title').textContent=m=='login'?'登录':'注册';document.getElementById('msg').textContent='';}
async function submit(){
  const u=document.getElementById('u').value.trim(),p=document.getElementById('p').value;
  const url=M=='login'?'/api/auth/login':'/api/auth/register';
  const r=await fetch(url,{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({username:u,password:p})});
  const j=await r.json().catch(()=>({}));
  if(r.ok){ if(M=='register'){mode('login');document.getElementById('msg').style.color='#4ade80';document.getElementById('msg').textContent='注册成功，请登录';} else {location.href='/';} }
  else { document.getElementById('msg').style.color='#f87171';document.getElementById('msg').textContent=({invalid_login:'用户名或密码错误',username_taken:'用户名已被占用',invalid_credentials:'用户名或密码格式不符',registration_closed:'当前未开放注册'})[j.error]||('失败: '+(j.error||r.status)); }
}
</script></body></html>"##;
