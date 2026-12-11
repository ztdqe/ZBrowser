// Browser-style link routing. Ordinary anchors only; never intercept form submits,
// script navigation, downloads, payment or authentication flows.
(()=>{
  if(window.top!==window)return;
  const pending=new Map();let sequence=0;
  Object.defineProperty(window,'zLinkAck',{value:id=>{const task=pending.get(id);if(task!==undefined){clearTimeout(task);pending.delete(id);}},configurable:false});
  const post=message=>{
    if(typeof window.ipc?.postMessage==='function'){window.ipc.postMessage(message);return true;}
    if(typeof window.chrome?.webview?.postMessage==='function'){window.chrome.webview.postMessage(message);return true;}
    return false;
  };
  const google=h=>/^(?:www\.)?google\.(?:com|ru|nl|de|fr|co\.uk|com\.tr|pl|es|it|ca|com\.au)$/.test(h.toLowerCase());
  const searchResult=(a,u)=>google(location.hostname)&&location.pathname==='/search'&&!!a.closest('#search,#rso,#main')&&(!!a.querySelector('h3')||!!a.closest('#search,#rso')&&(!google(u.hostname)||u.pathname==='/url'));
  const special=u=>/^(?:accounts|account|auth|oauth|login|signin|sso|passport|checkout|pay|payments|secure|id)\./i.test(u.hostname)||/(?:^|\/)(?:oauth2?|authorize|login|log-in|signin|sign-in|sso|auth|callback|checkout|payment|payments|pay)(?:[\/_-]|$)/i.test(u.pathname)||u.searchParams.has('redirect_uri')||u.searchParams.has('response_type');
  function route(event){
    if(!event.isTrusted||!navigator.userActivation?.isActive||event.defaultPrevented||event.altKey||!['click','auxclick'].includes(event.type))return;
    const middle=event.type==='auxclick'&&event.button===1;
    if(!middle&&(event.type!=='click'||event.button!==0))return;
    const a=event.composedPath().find(e=>e instanceof HTMLAnchorElement&&e.hasAttribute('href'));
    if(!a||a.hasAttribute('download')||a.hasAttribute('onclick')||a.isContentEditable)return;
    const raw=a.getAttribute('href');if(!raw||raw.startsWith('#'))return;
    let u;try{u=new URL(a.href,location.href)}catch{return}
    if(!['https:','http:'].includes(u.protocol)||u.username||u.password||special(u)||special(new URL(location.href)))return;
    // Named targets often participate in OAuth flows, so preserve them.
    const target=(a.getAttribute('target')||document.querySelector('base[target]')?.getAttribute('target')||'_self').toLowerCase();
    if(!['_self','_blank','_top','_parent'].includes(target))return;
    if(/\.(?:crx|zip|rar|7z|exe|msi|dmg|apk|wav|mp3|iso|tar|gz)(?:$|\/)/i.test(u.pathname))return;
    // Preserve the original URL (including any search redirects/referrer policy).
    // Ordinary clicks outside search use the website's native target unchanged.
    let mode=middle||event.ctrlKey||event.metaKey?'background':event.shiftKey?'window':'';
    if(mode){
      const request=Date.now().toString(36)+'-'+(++sequence).toString(36);
      try{if(!post(JSON.stringify([mode,u.href,request])))return;}catch{return;}
      event.preventDefault();
      const originalDocument=location.href;
      pending.set(request,setTimeout(()=>{
        pending.delete(request);
        if(location.href!==originalDocument)return;
        // In the event of a missing native reply, don't lose the navigation.
        // Modifier clicks use the native popup path if the bridge is unavailable.
        if(mode==='background')window.open(u.href,'_blank','noopener');
        else location.assign(u.href);
      },1200));
      return;
    }
    // Only actual search results should open an active new tab. Changing the
    // target lets Chromium handle the click normally, without canceling it.
    if(searchResult(a,u)&&target!=='_blank'){
      const old=a.getAttribute('target');a.setAttribute('target','_blank');
      setTimeout(()=>{if(a.getAttribute('target')!=='_blank')return;if(old===null)a.removeAttribute('target');else a.setAttribute('target',old)},0);
    }
  }
  // Bubble last, allowing the site's own event handlers to manage SPA navigation.
  window.addEventListener('click',route,false);window.addEventListener('auxclick',route,false);
})();
