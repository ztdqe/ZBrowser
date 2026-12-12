// Z site theme: transform painted colors, not the entire page or media.
(()=>{
 if(window.top!==window||window.__zSiteTheme)return;
 let mode='off',enabled=false,excluded=false,observer=null,queued=false,queue=[],pending=new WeakSet(),known=new Map();
 const skip='img,video,picture,canvas,svg,iframe,object,embed,script,style,link,meta';
 const media=matchMedia('(prefers-color-scheme: dark)');
 const google=()=>/^www\.google\.(?:com|ru|nl|de|fr|co\.uk|com\.tr|pl|es|it|ca|com\.au)$/.test(location.hostname)&&location.pathname==='/search';
 const rgb=v=>{let m=/^rgba?\(\s*([\d.]+)[, ]+([\d.]+)[, ]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)$/.exec(v);return m?[+m[1],+m[2],+m[3],m[4]===undefined?1:+m[4]]:null};
 const gray=c=>(c[0]*.2126+c[1]*.7152+c[2]*.0722)/255;
 const lum=c=>c.slice(0,3).map(v=>{v=Math.max(0,Math.min(255,v))/255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4}).reduce((a,v,i)=>a+v*[.2126,.7152,.0722][i],0);
 const fmt=c=>`rgba(${c.slice(0,3).map(v=>Math.round(Math.max(0,Math.min(255,v)))).join(',')},${c[3]})`;
 const contrast=(a,b)=>{let x=lum(a),y=lum(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)};
 const mix=(a,b,t)=>a.map((v,i)=>i===3?v:v*(1-t)+b[i]*t);
 const dark=c=>{let l=gray(c);if(l<.31)return c;let t=16+(1-l)*32;return [t+(c[0]-l*255)*.14,t+(c[1]-l*255)*.14,t+(c[2]-l*255)*.14,c[3]]};
 function restore(){for(let [e,props] of known){for(let [p,v,priority,applied] of props){if(e.style.getPropertyValue(p)===applied){if(v)e.style.setProperty(p,v,priority);else e.style.removeProperty(p)}}}known.clear();document.getElementById('z-dark-base')?.remove()}
 function put(e,p,v){let a=known.get(e)||[];let old=a.find(x=>x[0]===p);if(old&&e.style.getPropertyValue(p)===old[3]&&old[3]===v)return;if(old&&e.style.getPropertyValue(p)===old[3]){e.style.setProperty(p,v,'important');old[3]=e.style.getPropertyValue(p);return}if(old)a.splice(a.indexOf(old),1);let x=[p,e.style.getPropertyValue(p),e.style.getPropertyPriority(p),v];e.style.setProperty(p,v,'important');x[3]=e.style.getPropertyValue(p);a.push(x);known.set(e,a)}
 function background(e){let colors=[];for(let p=e;p&&p.nodeType===1;p=p.parentElement){let c=rgb(getComputedStyle(p).backgroundColor);if(c&&c[3]>.01){colors.push(c);if(c[3]>.98)break}}let result=[16,16,16,1];for(let c of colors.reverse())result=mix(result,c,c[3]);return result}
 function adjust(e){if(!enabled||!e.isConnected||!e.style||e.matches(skip)||e.closest('svg,video,picture,canvas'))return;
  let s=getComputedStyle(e),bg=rgb(s.backgroundColor),fg=rgb(s.color),img=s.backgroundImage,root=e===document.documentElement||e===document.body;
  // Some pages have a dark card on a light body. Never treat a single dark color as proof the page is already dark.
  if(bg&&bg[3]>.04&&gray(bg)>.31)put(e,'background-color',fmt(root?[16,16,16,bg[3]]:dark(bg)));
  else if(root&&google()&&bg&&bg[3]>.04)put(e,'background-color','#101010');
  // Preserve raster images; convert light CSS gradient stops only.
  if(img&&img!=='none'&&!/url\(/i.test(img)&&/gradient\(/i.test(img)){
    let changed=img.replace(/rgba?\([^)]*\)/g,v=>{let c=rgb(v);return c&&gray(c)>.31?fmt(dark(c)):v});if(changed!==img)put(e,'background-image',changed);
  }
  let b=background(e),hasImage=img&&img!=='none'&&/url\(/i.test(img);
  let required=lum(b)<.2?7:4.5;if(fg&&fg[3]>.05&&!hasImage&&contrast(fg,b)<required){let target=lum(b)<.35?[244,244,244,fg[3]]:[22,22,22,fg[3]];let candidate=fg;for(let t=.15;t<=1.05;t+=.15){candidate=mix(fg,target,Math.min(t,1));if(contrast(candidate,b)>=required)break}put(e,'color',fmt(candidate));}
  if(google()&&e.matches('#search a h3,#rso a h3,#search a:link h3'))put(e,'color','#8ab4f8');
  for(let p of ['border-top-color','border-right-color','border-bottom-color','border-left-color']){let c=rgb(s.getPropertyValue(p));if(c&&c[3]>.1&&gray(b)<.42&&gray(c)>.53)put(e,p,fmt(dark(c).map((v,i)=>i===3?v:v+28)))}
 }
 function drain(deadline){queued=false;if(!enabled){queue=[];pending=new WeakSet();return}let limit=0;while(queue.length&&limit++<180&&(!deadline||deadline.timeRemaining()>1||limit<10)){let e=queue.shift();pending.delete(e);adjust(e)}if(queue.length)schedule()}
 function schedule(){if(queued)return;queued=true;if(window.requestIdleCallback)requestIdleCallback(drain,{timeout:100});else setTimeout(()=>drain(null),25)}
 function enqueue(e){if(e?.nodeType===1&&!pending.has(e)&&queue.length<20000){pending.add(e);queue.push(e)}}
 function add(root){if(!root||root.nodeType!==1)return;enqueue(root);for(let e of root.querySelectorAll('*')){if(queue.length>=20000)break;enqueue(e)}schedule()}
 function reset(){enabled=false;observer?.disconnect();queue=[];pending=new WeakSet();restore()}
 function start(){if(!document.body)return;let wanted=(mode==='dark'||mode==='system'&&media.matches)&&!excluded;if(!wanted){reset();return}if(enabled){add(document.documentElement);return}enabled=true;
  let style=document.createElement('style');style.id='z-dark-base';style.textContent=':root{color-scheme:dark!important}html{background-color:#101010!important}::selection{background:#626262;color:#fff}input::placeholder,textarea::placeholder{color:#aaa!important}';
  if(google())style.textContent+='html,body,#main,#cnt,#rcnt,#center_col,#top_nav,#searchform,#searchform .sfbg{background-color:#101010!important}#search a h3,#rso a h3{color:#8ab4f8!important}';
  (document.head||document.documentElement).append(style);add(document.documentElement);
  observer=new MutationObserver(records=>{if(known.size>1000)for(let [e] of known)if(!e.isConnected)known.delete(e);for(let r of records){if(r.type==='childList')for(let e of r.addedNodes)add(e);else if(r.attributeName==='class')add(r.target);else if(r.attributeName==='style'){let p=known.get(r.target);if(!p||p.some(x=>r.target.style.getPropertyValue(x[0])!==x[3]))add(r.target)}}});observer.observe(document.documentElement,{childList:true,subtree:true,attributes:true,attributeFilter:['class','style']});
 }
 window.__zSiteTheme=(m,x)=>{mode=m;excluded=x;if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start,{once:true});else start()};media.addEventListener('change',()=>{reset();start()});
})();
