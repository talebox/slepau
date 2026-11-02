function e(e,t,a,i){Object.defineProperty(e,t,{get:a,set:i,enumerable:!0,configurable:!0})}var t=("u">typeof globalThis?globalThis:"u">typeof self?self:"u">typeof window?window:"u">typeof global?global:{}).parcelRequire0086,a=t.register;a("kxfUZ",function(a,i){e(a.exports,"diagram",function(){return k});var l=t("kZoDo"),r=t("1UIqZ"),n=t("j9DRU"),o=t("cn4et"),s=t("i3kxw"),c=t("cwNIc"),p=t("8aiM6"),d=t("gxLYz"),g=o.defaultConfig_default.pie,u={sections:new Map,showData:!1,config:g},h=u.sections,f=u.showData,m=structuredClone(g),w=(0,c.__name)(()=>structuredClone(m),"getConfig"),x=(0,c.__name)(()=>{h=new Map,f=u.showData,(0,o.clear)()},"clear"),b=(0,c.__name)(({label:e,value:t})=>{if(t<0)throw Error(`"${e}" has invalid value: ${t}. Negative values are not allowed in pie charts. All slice values must be >= 0.`);h.has(e)||(h.set(e,t),s.log.debug(`added new section: ${e}, with value: ${t}`))},"addSection"),S=(0,c.__name)(()=>h,"getSections"),D=(0,c.__name)(e=>{f=e},"setShowData"),y=(0,c.__name)(()=>f,"getShowData"),T={getConfig:w,clear:x,setDiagramTitle:o.setDiagramTitle,getDiagramTitle:o.getDiagramTitle,setAccTitle:o.setAccTitle,getAccTitle:o.getAccTitle,setAccDescription:o.setAccDescription,getAccDescription:o.getAccDescription,addSection:b,getSections:S,setShowData:D,getShowData:y},$=(0,c.__name)((e,t)=>{(0,l.populateCommonDb)(e,t),t.setShowData(e.showData),e.sections.map(t.addSection)},"populateDb"),v={parse:(0,c.__name)(async e=>{let t=await (0,p.parse)("pie",e);s.log.debug(t),$(t,T)},"parse")},_=(0,c.__name)(e=>`
  .pieCircle{
    stroke: ${e.pieStrokeColor};
    stroke-width : ${e.pieStrokeWidth};
    opacity : ${e.pieOpacity};
  }
  .pieCircle.highlighted{
    scale: 1.05;
    opacity: 1;
  }
  .pieCircle.highlightedOnHover:hover{
    transition-duration: 250ms;
    scale: 1.05;
    opacity: 1;
  }
  .pieOuterCircle{
    stroke: ${e.pieOuterStrokeColor};
    stroke-width: ${e.pieOuterStrokeWidth};
    fill: none;
  }
  .pieTitleText {
    text-anchor: middle;
    font-size: ${e.pieTitleTextSize};
    fill: ${e.pieTitleTextColor};
    font-family: ${e.fontFamily};
  }
  .slice {
    font-family: ${e.fontFamily};
    fill: ${e.pieSectionTextColor};
    font-size:${e.pieSectionTextSize};
    // fill: white;
  }
  .legend text {
    fill: ${e.pieLegendTextColor};
    font-family: ${e.fontFamily};
    font-size: ${e.pieLegendTextSize};
  }
`,"getStyles"),C=(0,c.__name)(e=>{let t=[...e.values()].reduce((e,t)=>e+t,0),a=[...e.entries()].map(([e,t])=>({label:e,value:t})).filter(e=>e.value/t*100>=1);return(0,d.pie)().value(e=>e.value).sort(null)(a)},"createPieArcs"),k={parser:v,db:T,renderer:{draw:(0,c.__name)((e,t,a,i)=>{s.log.debug("rendering pie chart\n"+e);let l=i.db,c=(0,o.getConfig2)(),p=(0,n.cleanAndMerge)(l.getConfig(),c.pie),g=(0,r.selectSvgElement)(t),u=g.append("g");u.attr("transform","translate(225,225)");let{themeVariables:h}=c,[f]=(0,n.parseFontSize)(h.pieOuterStrokeWidth);f??=2;let m=p.legendPosition,w=p.textPosition,x=p.donutHole>0&&p.donutHole<=.9?p.donutHole:0,b=(0,d.arc)().innerRadius(185*x).outerRadius(185),S=(0,d.arc)().innerRadius(185*w).outerRadius(185*w),D=u.append("g");D.append("circle").attr("cx",0).attr("cy",0).attr("r",185+f/2).attr("class","pieOuterCircle");let y=l.getSections(),T=C(y),$=[h.pie1,h.pie2,h.pie3,h.pie4,h.pie5,h.pie6,h.pie7,h.pie8,h.pie9,h.pie10,h.pie11,h.pie12],v=0;y.forEach(e=>{v+=e});let _=T.filter(e=>"0"!==(e.data.value/v*100).toFixed(0)),k=(0,d.scaleOrdinal)($).domain([...y.keys()]);D.selectAll("mySlices").data(_).enter().append("path").attr("d",b).attr("fill",e=>k(e.data.label)).attr("class",e=>{let t="pieCircle";return"hover"===p.highlightSlice?t+=" highlightedOnHover":p.highlightSlice===e.data.label&&(t+=" highlighted"),t}),D.selectAll("mySlices").data(_).enter().append("text").text(e=>(e.data.value/v*100).toFixed(0)+"%").attr("transform",e=>"translate("+S.centroid(e)+")").style("text-anchor","middle").attr("class","slice");let A=u.append("text").text(l.getDiagramTitle()).attr("x",0).attr("y",-200).attr("class","pieTitleText"),O=[...y.entries()].map(([e,t])=>({label:e,value:t})),z=u.selectAll(".legend").data(O).enter().append("g").attr("class","legend");z.append("rect").attr("width",18).attr("height",18).style("fill",e=>k(e.label)).style("stroke",e=>k(e.label)),z.append("text").attr("x",22).attr("y",14).text(e=>l.getShowData()?`${e.label} [${e.value}]`:e.label);let M=Math.max(...z.selectAll("text").nodes().map(e=>e?.getBoundingClientRect().width??0)),R=450,F=490,H=22*O.length;switch(m){case"center":z.attr("transform",(e,t)=>"translate("+(-M/2-22)+","+(22*t-22*O.length/2)+")");break;case"top":R+=H,z.attr("transform",(e,t)=>`translate(${-M/2-22}, ${22*t-185})`),D.attr("transform",()=>`translate(0, ${H+22})`);break;case"bottom":R+=H,z.attr("transform",(e,t)=>"translate("+(-M/2-22)+","+(22*t- -207)+")");break;case"left":F+=22+M,z.attr("transform",(e,t)=>"translate(-207,"+(22*t-22*O.length/2)+")"),D.attr("transform",()=>`translate(${M+18+4}, 0)`);break;default:F+=22+M,z.attr("transform",(e,t)=>"translate(216,"+(22*t-22*O.length/2)+")")}let P=A.node()?.getBoundingClientRect().width??0,W=Math.min(0,225-P/2),Z=Math.max(F,225+P/2)-W;g.attr("viewBox",`${W} 0 ${Z} ${R}`),(0,o.configureSvgSize)(g,R,Z,p.useMaxWidth)},"draw")},styles:_}}),a("kZoDo",function(a,i){function l(e,t){e.accDescr&&t.setAccDescription?.(e.accDescr),e.accTitle&&t.setAccTitle?.(e.accTitle),e.title&&t.setDiagramTitle?.(e.title)}e(a.exports,"populateCommonDb",function(){return l}),(0,t("cwNIc").__name)(l,"populateCommonDb")});