// Only style the Google results palette when Google itself is already dark.
// Never alter third-party pages (including Roblox) or invert their icons.
(()=>{
  if(window.top!==window)return;
  if(!/^(?:www\.)?google\.(?:com|ru|nl|de|fr|co\.uk|com\.tr|pl|es|it|ca|com\.au)$/.test(location.hostname.toLowerCase())||location.pathname!=='/search')return;
  const mq=matchMedia('(prefers-color-scheme: dark)');
  const css=`@media(prefers-color-scheme:dark){
    html,body,#main,#rcnt,#center_col,#search,#rso,#appbar,#top_nav,#sfcnt,#searchform{background-color:#101010!important}
    :root #search a h3,:root #rso a h3{color:#8ab4f8!important}
  }`;
  let style,observer;
  const luminance=value=>{let m=value.match(/^rgba?\(\s*(\d+(?:\.\d+)?)[, ]+\s*(\d+(?:\.\d+)?)[, ]+\s*(\d+(?:\.\d+)?)(?:\s*[,/]\s*([\d.]+))?\s*\)$/);return m&&(m[4]===undefined||+m[4]>.85)?(+m[1]*.2126 + +m[2]*.7152 + +m[3]*.0722):null;};
  const update=()=>{
    if(!document.body)return;
    if(style)style.disabled=true;
    const nativeBg=[document.body,document.documentElement].map(e=>luminance(getComputedStyle(e).backgroundColor)).find(v=>v!==null);
    const text=luminance(getComputedStyle(document.body).color);
    const nativeDark=nativeBg!==undefined&&nativeBg<100&&text!==null&&text>120;
    if(mq.matches&&nativeDark){
      if(!style){style=document.createElement('style');style.textContent=css;style.id='z-google-palette';(document.head||document.documentElement).append(style);}
      style.disabled=false;
    }
  };
  const start=()=>{update();observer=new MutationObserver(update);for(const el of [document.documentElement,document.body])if(el)observer.observe(el,{attributes:true,attributeFilter:['class','style','data-theme','data-color-scheme']});};
  mq.addEventListener('change',update);
  if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start,{once:true});else start();
  window.addEventListener('load',update,{once:true});
})();
