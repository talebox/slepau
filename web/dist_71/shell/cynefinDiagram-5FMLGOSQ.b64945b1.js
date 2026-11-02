function t(t,e,a,n){Object.defineProperty(t,e,{get:a,set:n,enumerable:!0,configurable:!0})}var e=("u">typeof globalThis?globalThis:"u">typeof self?self:"u">typeof window?window:"u">typeof global?global:{}).parcelRequire0086,a=e.register;a("dxVN1",function(a,n){t(a.exports,"diagram",function(){return B});var r=e("kZoDo"),i=e("1UIqZ"),o=e("j9DRU"),l=e("cn4et"),c=e("i3kxw"),s=e("cwNIc"),f=e("8aiM6"),d=(0,s.__name)(()=>({domains:new Map,transitions:[]}),"createDefaultData"),m=d(),p={getDomains:(0,s.__name)(()=>m.domains,"getDomains"),getTransitions:(0,s.__name)(()=>m.transitions,"getTransitions"),setDomains:(0,s.__name)(t=>{if(t)for(let e of t){let t=e.domain,a=(e.items??[]).map(t=>({label:t.label}));m.domains.set(t,{name:t,items:a})}},"setDomains"),setTransitions:(0,s.__name)(t=>{t&&(m.transitions=t.filter(t=>t.from!==t.to||(c.log.warn(`Cynefin: self-loop transition on domain "${t.from}" is not meaningful and will be skipped.`),!1)).map(t=>({from:t.from,to:t.to,label:t.label||void 0})))},"setTransitions"),getConfig:(0,s.__name)(()=>(0,o.cleanAndMerge)({...l.defaultConfig_default.cynefin,...(0,l.getConfig)().cynefin}),"getConfig"),clear:(0,s.__name)(()=>{(0,l.clear)(),m=d()},"clear"),setAccTitle:l.setAccTitle,getAccTitle:l.getAccTitle,setDiagramTitle:l.setDiagramTitle,getDiagramTitle:l.getDiagramTitle,getAccDescription:l.getAccDescription,setAccDescription:l.setAccDescription},y=(0,s.__name)(t=>{(0,r.populateCommonDb)(t,p),p.setDomains(t.domains),p.setTransitions(t.transitions)},"populate"),g={parse:(0,s.__name)(async t=>{let e=await (0,f.parse)("cynefin",t);c.log.debug(e),y(e)},"parse")};function x(t){let e=t+0x6d2b79f5|0;return e=Math.imul(e^e>>>15,1|e),(((e^=e+Math.imul(e^e>>>7,61|e))^e>>>14)>>>0)/0x100000000}function h(t){let e=0;for(let a=0;a<t.length;a++)e=(e<<5)-e+t.charCodeAt(a)|0;return e}function u(t,e){return"number"==typeof t&&Number.isFinite(t)&&0!==t?t:h(e)}function $(t,e,a,n){let r=t/2,i=n??.015*t,o=e/7,l=[];for(let t=0;t<=7;t++){let e=x(a+17*t)*i*2-i;l.push({x:r+e,y:t*o})}let c=`M${l[0].x},${l[0].y}`;for(let t=0;t<l.length-1;t++){let e=l[t],n=l[t+1],r=(e.y+n.y)/2,o=1.5*i*(t%2==0?1:-1)*x(a+31*t+7),s=e.x+o,f=n.x-o;c+=` C${s},${r} ${f},${r} ${n.x},${n.y}`}return c}function b(t,e,a,n){let r=e/2,i=n??.015*e,o=t/7,l=[];for(let t=0;t<=7;t++){let e=x(a+23*t)*i*2-i;l.push({x:t*o,y:r+e})}let c=`M${l[0].x},${l[0].y}`;for(let t=0;t<l.length-1;t++){let e=l[t],n=l[t+1],r=(e.x+n.x)/2,o=1.5*i*(t%2==0?1:-1)*x(a+37*t+11),s=e.y+o,f=n.y-o;c+=` C${r},${s} ${r},${f} ${n.x},${n.y}`}return c}function w(t,e){let a=t/2,n=.5*e,r=.03*t;return`M${a},${n} C${a+r},${n+(e-n)*.2} ${a-1.5*r},${n+(e-n)*.55} ${a+.5*r},${n+(e-n)*.75} C${a-r},${n+(e-n)*.85} ${a+.3*r},${n+(e-n)*.95} ${a},${e}`}function _(t,e,a,n){return`M${t-a},${e} A${a},${n} 0 1,1 ${t+a},${e} A${a},${n} 0 1,1 ${t-a},${e} Z`}(0,s.__name)(x,"seededRandom"),(0,s.__name)(h,"hashString"),(0,s.__name)(u,"resolveSeed"),(0,s.__name)($,"generateFoldPath"),(0,s.__name)(b,"generateHorizontalBoundary"),(0,s.__name)(w,"generateCliffPath"),(0,s.__name)(_,"generateConfusionPath");var C={complex:{model:"Probe → Sense → Respond",practice:"Emergent Practices"},complicated:{model:"Sense → Analyse → Respond",practice:"Good Practices"},clear:{model:"Sense → Categorise → Respond",practice:"Best Practices"},chaotic:{model:"Act → Sense → Respond",practice:"Novel Practices"},confusion:{model:"",practice:"Disorder"}},D=(0,s.__name)((t,e)=>{let a=t/2,n=e/2;return{complex:{cx:a/2,cy:n/2,x:0,y:0,w:a,h:n},complicated:{cx:a+a/2,cy:n/2,x:a,y:0,w:a,h:n},chaotic:{cx:a/2,cy:n+n/2,x:0,y:n,w:a,h:n},clear:{cx:a+a/2,cy:n+n/2,x:a,y:n,w:a,h:n},confusion:{cx:a,cy:n,x:.7*a,y:.7*n,w:.6*a,h:.6*n}}},"getDomainLayouts"),T=(0,s.__name)(()=>{let t=(0,l.getThemeVariables)(),e=(0,l.getConfig)();return(0,o.cleanAndMerge)(t,e.themeVariables).cynefin},"getCynefinDomainColors"),k=(0,s.__name)((t,e,a,n)=>{let r=n.db,o=r.getDomains(),s=r.getTransitions(),f=r.getDiagramTitle(),d=r.getAccTitle(),m=r.getAccDescription(),p=r.getConfig(),y=T();c.log.debug("Rendering Cynefin diagram");let g=p.width,x=p.height,h=p.padding,k=p.showDomainDescriptions,A=p.boundaryAmplitude,B=g+2*h,S=x+2*h,M={complex:y.complexBg,complicated:y.complicatedBg,clear:y.clearBg,chaotic:y.chaoticBg,confusion:y.confusionBg},v=(0,i.selectSvgElement)(e);(0,l.configureSvgSize)(v,S,B,p.useMaxWidth??!0),v.attr("viewBox",`0 0 ${B} ${S}`),d&&v.append("title").text(d),m&&v.append("desc").text(m);let z=v.append("g").attr("transform",`translate(${h}, ${h})`),I=D(g,x),L=u(p.seed,e),P=z.append("g").attr("class","cynefin-backgrounds"),R=["complex","complicated","chaotic","clear"];for(let t of R){let e=I[t];P.append("rect").attr("class","cynefinDomain").attr("x",e.x).attr("y",e.y).attr("width",e.w).attr("height",e.h).attr("fill",M[t]).attr("fill-opacity",.4).attr("stroke","none")}let F=z.append("g").attr("class","cynefin-boundaries");F.append("path").attr("class","cynefinBoundary").attr("d",$(g,x,L,A)).attr("fill","none"),F.append("path").attr("class","cynefinBoundary").attr("d",b(g,x,L+100,A)).attr("fill","none"),F.append("path").attr("class","cynefinCliff").attr("d",w(g,x)).attr("fill","none");let N=.15*g,V=.15*x;z.append("path").attr("class","cynefinConfusion").attr("d",_(g/2,x/2,N,V)).attr("fill",M.confusion).attr("fill-opacity",.5);let W=z.append("g").attr("class","cynefin-labels");for(let t of R){let e=I[t];W.append("text").attr("class","cynefinDomainLabel").attr("x",e.cx).attr("y",k?e.cy-30:e.cy).attr("text-anchor","middle").attr("dominant-baseline","middle").text(t.charAt(0).toUpperCase()+t.slice(1))}if(W.append("text").attr("class","cynefinDomainLabel").attr("x",g/2).attr("y",k?x/2-10:x/2).attr("text-anchor","middle").attr("dominant-baseline","middle").text("Confusion"),k){let t=z.append("g").attr("class","cynefin-subtitles");for(let e of R){let a=I[e],n=C[e];t.append("text").attr("class","cynefinSubtitle").attr("x",a.cx).attr("y",a.cy-10).attr("text-anchor","middle").attr("dominant-baseline","middle").text(n.model),t.append("text").attr("class","cynefinSubtitle").attr("x",a.cx).attr("y",a.cy+5).attr("text-anchor","middle").attr("dominant-baseline","middle").text(n.practice)}t.append("text").attr("class","cynefinSubtitle").attr("x",g/2).attr("y",x/2+8).attr("text-anchor","middle").attr("dominant-baseline","middle").text(C.confusion.practice)}let E=z.append("g").attr("class","cynefin-items");for(let t of["complex","complicated","chaotic","clear","confusion"]){let e,a=o.get(t);if(!a||0===a.items.length)continue;let n=I[t],r="confusion"===t,i=a.items,l=0;if(r&&a.items.length>3&&(l=a.items.length-3,i=a.items.slice(0,3)),r){let t=k?22:14;e=n.cy+t}else e=n.cy+(k?25:15);if([...i].forEach((a,r)=>{let i=e+30*r,o=E.append("g"),l=o.append("text").attr("class","cynefinItemText").attr("x",0).attr("y",13).attr("text-anchor","middle").attr("dominant-baseline","central").text(a.label),c=7*a.label.length,s=l.node();if(s&&"function"==typeof s.getBBox){let t=s.getBBox();t.width>0&&(c=t.width)}let f=c+20,d=n.cx-f/2;o.attr("transform",`translate(${d}, ${i})`),o.insert("rect","text").attr("class","cynefinItem").attr("x",0).attr("y",0).attr("width",f).attr("height",26).attr("rx",4).attr("ry",4).attr("fill",M[t]).attr("fill-opacity",.95),l.attr("x",f/2).attr("y",13)}),l>0){let a=e+30*i.length,r=`+${l} more`,o=E.append("g"),c=o.append("text").attr("class","cynefinItemText").attr("x",0).attr("y",13).attr("text-anchor","middle").attr("dominant-baseline","central").text(r),s=7*r.length,f=c.node();if(f&&"function"==typeof f.getBBox){let t=f.getBBox();t.width>0&&(s=t.width)}let d=s+20,m=n.cx-d/2;o.attr("transform",`translate(${m}, ${a})`),o.insert("rect","text").attr("class","cynefinItemOverflow").attr("x",0).attr("y",0).attr("width",d).attr("height",26).attr("rx",4).attr("ry",4).attr("fill",M[t]).attr("fill-opacity",.6),c.attr("x",d/2).attr("y",13)}}if(s.length>0){let t=v.select("defs").empty()?v.append("defs"):v.select("defs"),a=`cynefin-arrow-${e}`;t.append("marker").attr("id",a).attr("viewBox","0 0 10 10").attr("refX",9).attr("refY",5).attr("markerWidth",6).attr("markerHeight",6).attr("orient","auto-start-reverse").append("path").attr("d","M 0 0 L 10 5 L 0 10 z").attr("class","cynefinArrowHead");let n=z.append("g").attr("class","cynefin-arrows");s.forEach(t=>{let e=I[t.from],r=I[t.to];if(!e||!r)return;if(t.from===t.to)return void c.log.warn(`Cynefin renderer: skipping self-loop on domain "${t.from}"`);let i=e.cx,o=e.cy,l=r.cx,s=r.cy,f=l-i,d=s-o,m=Math.sqrt(f*f+d*d),p=.15*m,y=(i+l)/2+-d/m*p,g=(o+s)/2+f/m*p;n.append("path").attr("class","cynefinArrowLine").attr("d",`M${i},${o} Q${y},${g} ${l},${s}`).attr("fill","none").attr("marker-end",`url(#${a})`),t.label&&n.append("text").attr("class","cynefinArrowLabel").attr("x",y).attr("y",g-6).attr("text-anchor","middle").attr("dominant-baseline","auto").text(t.label)})}f&&z.append("text").attr("class","cynefinTitle").attr("x",g/2).attr("y",-h/2).attr("text-anchor","middle").attr("dominant-baseline","middle").text(f)},"draw"),A=(0,s.__name)(()=>{let t=(0,l.getThemeVariables)(),e=(0,l.getConfig)();return(0,o.cleanAndMerge)(t,e.themeVariables).cynefin},"getCynefinTheme"),B={parser:g,db:p,renderer:{draw:k},styles:(0,s.__name)(()=>{let t=A();return`
	.cynefinDomain {
		stroke: none;
	}
	.cynefinDomainLabel {
		font-size: ${t.domainFontSize}px;
		font-weight: bold;
		fill: ${t.labelColor};
	}
	.cynefinSubtitle {
		font-size: ${t.itemFontSize-1}px;
		fill: ${t.textColor};
		font-style: italic;
	}
	.cynefinItem {
		fill-opacity: 0.95;
		stroke: ${t.boundaryColor};
		stroke-width: 1;
	}
	.cynefinItemText {
		font-size: ${t.itemFontSize}px;
		fill: ${t.textColor};
	}
	.cynefinItemOverflow {
		fill-opacity: 0.6;
		stroke: ${t.boundaryColor};
		stroke-width: 1;
		stroke-dasharray: 3 2;
	}
	.cynefinBoundary {
		stroke: ${t.boundaryColor};
		stroke-width: ${t.boundaryWidth};
		stroke-dasharray: 6 3;
	}
	.cynefinCliff {
		stroke: ${t.cliffColor};
		stroke-width: ${t.cliffWidth};
	}
	.cynefinConfusion {
		stroke: ${t.boundaryColor};
		stroke-width: 1.5;
		stroke-dasharray: 4 2;
	}
	.cynefinArrowLine {
		stroke: ${t.arrowColor};
		stroke-width: ${t.arrowWidth};
		fill: none;
	}
	.cynefinArrowHead {
		fill: ${t.arrowColor};
		stroke: none;
	}
	.cynefinArrowLabel {
		font-size: ${t.itemFontSize-1}px;
		fill: ${t.textColor};
	}
	.cynefinTitle {
		font-size: ${t.domainFontSize+2}px;
		font-weight: bold;
		fill: ${t.labelColor};
	}
	`},"styles")}}),a("kZoDo",function(a,n){function r(t,e){t.accDescr&&e.setAccDescription?.(t.accDescr),t.accTitle&&e.setAccTitle?.(t.accTitle),t.title&&e.setDiagramTitle?.(t.title)}t(a.exports,"populateCommonDb",function(){return r}),(0,e("cwNIc").__name)(r,"populateCommonDb")});