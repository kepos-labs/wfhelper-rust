const assert = require('node:assert/strict');
const { spawn, execFileSync } = require('node:child_process');
const fs = require('node:fs/promises');
const { createServer } = require('node:net');
const { once } = require('node:events');
const { setTimeout: delay } = require('node:timers/promises');
const path = require('node:path');
const { chromium, _electron } = require('playwright');
const [, , tauriExe, electronExe] = process.argv;
assert.equal(process.platform, 'win32');
assert.equal(process.env.GITHUB_ACTIONS, 'true', 'Run on a disposable GitHub runner.');
assert.equal(process.env.RUNNER_ENVIRONMENT, 'github-hosted');
assert(process.env.WF_BENCH_ROOT && tauriExe && electronExe);
assert(tauriExe.startsWith(process.env.WF_BENCH_ROOT) && electronExe.startsWith(process.env.WF_BENCH_ROOT));
const out = path.join(process.env.WF_BENCH_ROOT, 'runs');
const ids = ['Acceltra','Braton','Boltor','Burston'].flatMap(g => ['Barrel','Receiver','Stock'].map(part => '/Lotus/Types/Recipes/Weapons/WeaponParts/' + g + 'Prime' + part));
const inventory = { Suits: [], PlayerLevel: 15, MiscItems: ids.map(ItemType => ({ItemType, ItemCount: 2})) };
const knownRoaming = execFileSync('pwsh',['-NoProfile','-Command',"[Environment]::GetFolderPath('ApplicationData')"],{encoding:'utf8',windowsHide:true}).trim();
function perf(pid) {
  return JSON.parse(execFileSync('pwsh',['-NoProfile','-File',path.join(__dirname, 'qa-windows-benchmark-memory.ps1'),'-RootProcessId',String(pid)],{encoding:'utf8',windowsHide:true}));
}
async function allocatePort() {
  const listener = createServer().listen(0,'127.0.0.1');
  await once(listener,'listening');
  const port = listener.address().port;
  await new Promise(resolve => listener.close(resolve));
  return port;
}
const deny = createServer(socket => socket.once('data', () => socket.end('HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n')));
const results = [];
async function benchmark(app, n) {
  const run = out + '/' + app + '-' + n;
  await fs.mkdir(run,{recursive:true});
  const snapshot = run + '/inventory.json';
  await fs.writeFile(snapshot,JSON.stringify(inventory),{flag:'wx'});
  const offline = 'http://127.0.0.1:' + deny.address().port;
  const env = {...process.env, HTTPS_PROXY:offline, HTTP_PROXY:offline, ALL_PROXY:offline, NO_PROXY:'127.0.0.1,localhost'};
  delete env.ELECTRON_RUN_AS_NODE;
  let child, browser, instance, page, pid, pref, client, electronWindow;
  try {
    let started;
    if (app === 'Tauri') {
      const port = await allocatePort();
      pref = path.join(knownRoaming,'lab.kepos.wfhelper','inventory-source.json');
      await fs.mkdir(path.dirname(pref),{recursive:true});
      await fs.writeFile(pref,JSON.stringify(snapshot),{flag:'wx'});
      started = performance.now();
      child = spawn(tauriExe,[snapshot],{env:{...env,WEBVIEW2_USER_DATA_FOLDER:run+'/webview', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port='+port+' --proxy-server='+offline},windowsHide:true,stdio:'ignore'});
      await once(child,'spawn');
      pid = child.pid;
      const endpoint = 'http://127.0.0.1:'+port;
      let target;
      for(let i=0;i<100;i++){
        if(child.exitCode!==null) throw new Error('Tauri exited');
        target=(await fetch(endpoint+'/json/list').then(r=>r.json()).catch(()=>[])).find(p=>p.type==='page');
        if(target) break;
        await delay(100);
      }
      assert(target);
      browser=await chromium.connectOverCDP(endpoint);
      page=browser.contexts()[0].pages()[0];
      client = await page.context().newCDPSession(page);
      await client.send('Emulation.setDeviceMetricsOverride',{width:800,height:600,deviceScaleFactor:1,mobile:false});
      await page.locator('nav').getByRole('button',{name:'Inventaire',exact:true}).evaluate(button=>button.click());
      await page.getByLabel('Affichage').selectOption('cards');
      await page.locator('.inventory-cards').getByText(/Braton Prime/i).first().waitFor({state:'attached',timeout:30000});
    } else {
      const user = run+'/user';
      await fs.mkdir(user);
      await fs.writeFile(user+'/inventory-reload-state.json',JSON.stringify({inventorySource:'manual',inventoryPath:snapshot}),{flag:'wx'});
      started = performance.now();
      instance = await _electron.launch({ executablePath:electronExe,args:['--proxy-server='+offline],env:{...env,WFHELPER_USER_DATA:user,APPDATA:run+'/roaming',LOCALAPPDATA:run+'/local',WFHELPER_DISABLE_DBWIN:'1',WFHELPER_DISABLE_KEYBOARD_HOOK:'1',WF_DISABLE_AUTO_UPDATE:'1',WFHELPER_EE_LOG:run+'/EE.log'},timeout:30000});
      pid=instance.process().pid;
      page=await instance.firstWindow({timeout:30000});
      await page.evaluate(() => { localStorage.setItem('setup-completed-v2','1'); localStorage.setItem('setup-completed','1'); });
      await page.reload({waitUntil:'load'});
      electronWindow = await instance.browserWindow(page);
      client = await page.context().newCDPSession(page);
      await page.locator('#sidebar [data-view="inventory"]').evaluate(button=>button.click());
      await page.locator('[data-tour-tab="all_parts"]').evaluate(button=>button.click());
      await page.locator('.item-card').getByText(/Braton Prime/i).first().waitFor({state:'attached',timeout:30000});
    }
    const readyMs=Math.round(performance.now()-started);
    if (electronWindow) {
      // The app sets automatic zoom on did-finish-load and window moves.
      // Normalize after both navigation and tab selection have settled.
      await electronWindow.evaluate(window => window.webContents.setZoomFactor(1));
      await client.send('Emulation.setDeviceMetricsOverride',{width:800,height:600,deviceScaleFactor:1,mobile:false});
    }
    const dimensions=await page.evaluate(()=>[innerWidth,innerHeight]);
    console.log(JSON.stringify({app,n,dimensions,zoom:electronWindow && await electronWindow.evaluate(window => window.webContents.getZoomFactor())}));
    assert.deepEqual(dimensions,[800,600]);
    const itemCards = app === 'Tauri' ? page.locator('.inventory-cards > button') : page.locator('.item-card');
    const cardCount = await itemCards.count();
    assert.equal(cardCount, ids.length, 'Compare the same twelve inventory cards.');
    console.log(JSON.stringify({app,n,readyMs,dimensions,pid}));
    const samples=[];
    await delay(30000);
    assert.deepEqual(await page.evaluate(()=>[innerWidth,innerHeight]), dimensions, 'Viewport changed during warm-up.');
    for(let i=0;i<10;i++){
      const before=performance.now();
      samples.push(perf(pid));
      if(i<9) await delay(Math.max(0,1000-(performance.now()-before)));
    }
    results.push({app,n,readyMs,dimensions,cardCount,samples});
    await fs.writeFile(out+'/evidence.json',JSON.stringify(results,null,2));
    console.log(JSON.stringify({app,n,sampleCount:samples.length,medianPrivate:samples.map(s=>s.private).sort((a,b)=>a-b)[4]}));
  } finally {
    if(browser) await browser.close();
    if(child?.exitCode===null){
      const exited = once(child, 'exit');
      child.kill();
      await exited;
    }
    if(instance) await instance.close();
    if(pref) await fs.unlink(pref);
  }
}
(async () => {
  await fs.mkdir(out);
  deny.listen(0,'127.0.0.1');
  await once(deny,'listening');
  try {
    const all=[['Tauri',1],['Electron',1],['Electron',2],['Tauri',2],['Tauri',3],['Electron',3]];
    for (const [app,n] of process.env.WF_BENCH_PILOT ? all.slice(0,2) : all) await benchmark(app,n);
    console.log('Evidence: '+out+'/evidence.json');
  } finally {
    deny.close();
  }
})().catch(err=>{console.error(err); process.exitCode=1;});
