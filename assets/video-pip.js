// Use a trusted gesture in the video document; no URL extraction, extra WebView or stream copying.
(()=>{
  if(window.top!==window||!/^https?:$/.test(location.protocol))return;
  if(!('requestPictureInPicture' in HTMLVideoElement.prototype))return;
  let host=null,button=null,current=null,hideTimer=0,lastMove=0;
  const clear=()=>{clearTimeout(hideTimer);hideTimer=0;};
  const hide=()=>{clear();if(host)host.style.setProperty('display','none','important');current=null;};
  const eligible=v=>v instanceof HTMLVideoElement&&v.isConnected&&v.readyState>=1&&v.videoWidth>0&&!v.disablePictureInPicture&&document.pictureInPictureEnabled;
  const toggle=async v=>{
    try{
      if(document.pictureInPictureElement){await document.exitPictureInPicture();return;}
      if(!eligible(v))return;
      await v.requestPictureInPicture();
      hide();
    }catch(e){if(button){button.title='Картинка в картинке недоступна на этом видео';button.setAttribute('aria-label',button.title);}}
  };
  function mount(){
    if(host?.isConnected)return;
    host=document.createElement('div');host.style.cssText='all:initial!important;position:fixed!important;z-index:2147483647!important;display:none!important;width:36px!important;height:36px!important;';
    const root=host.attachShadow({mode:'closed'});button=document.createElement('button');button.type='button';button.title='Картинка в картинке (Alt+Shift+P)';button.setAttribute('aria-label',button.title);
    button.style.cssText='box-sizing:border-box;width:36px;height:36px;display:grid;place-items:center;background:rgba(15,15,15,.86);color:#fff;border:1px solid rgba(255,255,255,.22);border-radius:8px;cursor:pointer;padding:7px;box-shadow:0 2px 8px #0005;';
    button.innerHTML='<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><rect x="12" y="12" width="7" height="5" rx="1" fill="currentColor" stroke="none"/></svg>';
    button.addEventListener('pointerenter',clear);button.addEventListener('pointerleave',()=>{clear();hideTimer=setTimeout(hide,600);});
    button.addEventListener('click',e=>{if(!e.isTrusted)return;e.preventDefault();e.stopPropagation();toggle(current);});root.append(button);document.documentElement.append(host);
  }
  function show(v,r){
    if(document.fullscreenElement||document.pictureInPictureElement||r.width<160||r.height<90)return hide();
    mount();current=v;clear();button.title='Картинка в картинке (Alt+Shift+P)';button.setAttribute('aria-label',button.title);
    host.style.setProperty('left',Math.max(4,Math.min(innerWidth-40,r.right-48))+'px','important');host.style.setProperty('top',Math.max(4,Math.min(innerHeight-40,r.top+12))+'px','important');host.style.setProperty('display','block','important');
  }
  document.addEventListener('pointermove',e=>{
    if(!e.isTrusted||document.hidden||e.composedPath().includes(host))return;
    const now=performance.now();if(now-lastMove<100)return;lastMove=now;
    // Players often place their controls above the actual video, so use visible geometry.
    let best=null,rect=null,area=0;
    for(const v of document.querySelectorAll('video')){if(!eligible(v))continue;const r=v.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)continue;const a=r.width*r.height;if(a>area){best=v;rect=r;area=a;}}
    if(best)show(best,rect);else if(current&&!hideTimer)hideTimer=setTimeout(hide,600);
  },{passive:true,capture:true});
  document.addEventListener('keydown',e=>{
    if(!e.isTrusted||e.repeat||!e.altKey||!e.shiftKey||e.ctrlKey||e.metaKey||e.code!=='KeyP'||e.target?.closest?.('input,textarea,select,[contenteditable]'))return;
    const videos=[...document.querySelectorAll('video')].filter(eligible);videos.sort((a,b)=>Number(a.paused)-Number(b.paused)||b.videoWidth*b.videoHeight-a.videoWidth*a.videoHeight);
    if(document.pictureInPictureElement||videos.length){e.preventDefault();toggle(videos[0]);}
  },true);
  for(const name of ['scroll','fullscreenchange','visibilitychange','enterpictureinpicture'])document.addEventListener(name,hide,true);
  window.addEventListener('resize',hide,{passive:true});
})();
