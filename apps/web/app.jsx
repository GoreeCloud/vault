// SPDX-License-Identifier: GPL-3.0-only
import React, {useState, useRef, useEffect} from 'react';
import {createRoot} from 'react-dom/client';
import {inspect} from './inspect.mjs';

const messages = {
  paired: 'Both section lengths match. The one-time codes section may be empty.',
  single: 'The vault length matches. There is no separate section for one-time codes.',
  invalid: 'The file is incomplete or its layout is inconsistent. Keep the original and try a new export.',
  unknown: 'No portable backup header found. Older backups need the original Vault app.',
  version: 'This backup needs a different version of Vault.',
  error: 'Unable to read this file. Choose a readable local copy.',
  busy: 'Checking the header…'
};

function App() {
  const picker = useRef(null);
  const [result,set] = useState('');
  const [offline,status] = useState('Preparing offline access…');
  useEffect(() => {
    const fail = () => status('Offline access unavailable');
    if (!navigator.serviceWorker) return fail();
    navigator.serviceWorker.register('/worker.js').then(async registration => {
      const pending = registration.installing;
      pending?.addEventListener('statechange', () => {
        if (pending.state === 'redundant' && !registration.active) fail();
      });
      await navigator.serviceWorker.ready;
      status('Available offline');
    }).catch(fail);
  }, []);
  async function select(event) {
    const file = event.target.files[0];
    event.target.value = '';
    if (!file) return;
    set('busy');
    try { set(await inspect(file)); } catch { set('error'); }
  }
  return <main>
    <header><img src="/vault.svg" alt="" width="48" height="48"/>Vault <small>{offline}</small></header>
    <h1>Check a backup</h1>
    <p>Check whether an Android export has a separate section for one-time codes.</p>
    <strong>Preview · Use sample files only</strong>
    <input hidden type="file" ref={picker} onChange={select}/>
    <div><button disabled={result === 'busy'} onClick={()=>picker.current.click()}>Choose a backup</button>
    {result && result !== 'busy' && <button className="clear" onClick={()=>set('')}>Clear result</button>}</div>
    <output role="status" data-result={result}>{messages[result]}</output>
    <footer><b>On this device only</b>
    <p>Vault reads up to 27 header bytes and compares the lengths with the file size. It never uploads or saves the file.</p>
    <p>A matching layout cannot prove that the contents are intact or that you can unlock them. Keep the original until you’ve tested a restore.</p></footer>
  </main>;
}
createRoot(document.getElementById('root')).render(<App/>);
