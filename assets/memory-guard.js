// A conservative advisory guard for sleeping tabs. Never read or transmit field values.
// Unknown, interactive, embedded or media documents are not eligible for hard suspension.
(()=>{
  if(window.top!==window||!/^https?:$/.test(location.protocol))return;
  let protectedPage=false, lastSent=null, ready=false, observer=null, timer=0;
  const risky='form,input,textarea,select,[contenteditable]:not([contenteditable="false"]),[role="textbox"],audio,video,iframe,frame,embed,object,canvas';
  const report=protect=>{
    if(lastSent===protect)return;
    try{
      const message=JSON.stringify(['z_memory_guard',location.href,protect]);
      if(typeof window.ipc?.postMessage==='function')window.ipc.postMessage(message);
      else if(typeof window.chrome?.webview?.postMessage==='function')window.chrome.webview.postMessage(message);
      else return;
      lastSent=protect;
    }catch{}
  };
  const protect=()=>{protectedPage=true;report(true);observer?.disconnect();clearTimeout(timer);};
  const check=()=>{
    timer=0;
    if(protectedPage)return;
    if(document.querySelector(risky)||navigator.mediaSession?.playbackState==='playing'){protect();return;}
    if(ready)report(false);
  };
  const defer=()=>{if(!timer&&!protectedPage)timer=setTimeout(check,250);};
  // User interaction and any editing are sticky for this document, even after a form disappears.
  for(const name of ['beforeinput','input','change','play','playing','dragenter','drop','submit']){
    document.addEventListener(name,ev=>{if(ev.isTrusted)protect();},true);
  }
  // Clicking an ordinary navigation link is not an edit. Non-navigation controls remain conservative.
  document.addEventListener('pointerdown',ev=>{if(ev.isTrusted&&ev.target?.closest?.('button,[role="button"],input,textarea,select,[contenteditable],canvas'))protect();},true);
  document.addEventListener('keydown',ev=>{if(ev.isTrusted&&ev.target?.closest?.('input,textarea,select,[contenteditable],[role="textbox"]'))protect();},true);
  let mediaLast=null;
  const mediaCheck=()=>{
    const active=!!document.pictureInPictureElement||[...document.querySelectorAll('audio,video')].some(v=>!v.paused&&!v.ended)||navigator.mediaSession?.playbackState==='playing';
    if(mediaLast===active)return;
    try{const msg=JSON.stringify(['z_media_guard',location.href,active]);if(typeof window.ipc?.postMessage==='function')window.ipc.postMessage(msg);else if(typeof window.chrome?.webview?.postMessage==='function')window.chrome.webview.postMessage(msg);else return;mediaLast=active;}catch{}
  };
  for(const name of ['play','playing','pause','ended','emptied','enterpictureinpicture','leavepictureinpicture','visibilitychange'])document.addEventListener(name,mediaCheck,true);
  if(document.readyState==='complete')mediaCheck();else window.addEventListener('load',mediaCheck,{once:true});
  // If a web app requests a call/screen-share after initial inspection, Chromium's native
  // TrySuspend policy remains an additional independent guard. Unknown/embedded sites stay protected.
  const start=()=>{
    if(protectedPage)return;
    observer=new MutationObserver(defer);
    observer.observe(document.documentElement,{subtree:true,childList:true,attributes:true,attributeFilter:['contenteditable','role','type','src']});
    ready=true;check();
  };
  if(document.readyState==='complete')setTimeout(start,1500);
  else window.addEventListener('load',()=>setTimeout(start,1500),{once:true});
})();
