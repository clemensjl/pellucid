// A low-resolution landscape drawn once per layout. Each ridge uses a seeded walk.
const canvas = document.querySelector("canvas");
const ctx = canvas.getContext("2d");
const dark = matchMedia("(prefers-color-scheme: dark)");
function paint() {
  const box = canvas.getBoundingClientRect();
  const narrow = box.width < 820;
  const w = canvas.width = Math.round(box.width / (narrow ? 3 : 4));
  const h = canvas.height = Math.round(box.height * w / box.width);
  const xSun = Math.round(w * .76);
  const lake = Math.round(h * (narrow ? .84 : .81));
  const radius = Math.round(Math.min(w * .088, h * .16));
  const ySun = lake - Math.round(radius * 1.62);
  let seed = 41;
  function rand() {
    seed = seed * 16807 % 2147483647;
    return seed / 2147483647;
  }
  function rect(x,y,width,height,color) {
    ctx.fillStyle = color;
    ctx.fillRect(Math.floor(x),Math.floor(y),Math.ceil(width),Math.ceil(height));
  }
  const night = dark.matches;
  const ink = "#101d30";
  const light = night ? "#fff3c6" : "#fffcdb";
  const sky = ctx.createLinearGradient(0,0,0,lake);
  sky.addColorStop(0,night ? "#101d30" : "#b9dbe4");
  sky.addColorStop(.55,night ? "#263e68" : "#f9e4c7");
  sky.addColorStop(1,night ? "#c18083" : "#ff9866");
  rect(0,0,w,h,sky);
  if(night) for(let i=0;i<w/3;i++) {
    const x=rand()*w, y=rand()*lake;
    if(x>w*.5 && y>h*.14) rect(x,y,1,1,"#fff4cd99");
  }
  for(let y=-radius;y<=radius;y++) {
    const dx = Math.round(Math.sqrt(radius*radius-y*y));
    rect(xSun-dx,ySun+y,dx*2,1,light);
  }
  for(let i=0;i<20;i++) {
    let x = w*(.45+rand()*.6), y = ySun+(rand()-.7)*radius*2.7;
    for(let j=0;j<7;j++) rect(x+rand()*22,y+rand()*3,rand()*13+2,1,night?"#fba9a524":"#fff7dd80");
  }
  for(const [x,y] of [[.62,.35],[.66,.32],[.69,.36]]) {
    if(narrow) break;
    for(let i=-3;i<=3;i++) rect(x*w+i,y*h-Math.min(2,Math.abs(i)),1,1,night?light:ink);
  }
  function ridge(points, color, trees=0) {
    let jitter=0;
    for(let x=0;x<w;x++){
      const p=x/w*(points.length-1), i=Math.floor(p);
      jitter=jitter*.85+rand()*1.7-.85;
      const elevation = points[i]+(points[i+1]-points[i])*(p-i);
      const y=lake-Math.round(elevation*(elevation<0 ? h-lake : radius)+jitter);
      rect(x,y,1,h-y,color);
      if(trees && rand()<.36) pine(x,y,2+Math.floor(rand()*trees),color);
    }
  }
  function pine(x,y,size,c) {
    rect(x,y-size,1,size+1,c);
    for(let i=2;i<size*.9;i++) {
      const dx=Math.round(i*(.12+rand()*.12));
      rect(x-dx,y-size+i,dx*2+1,1,c);
    }
  }
  ridge([1,.6,.4,.4,.6,.55,.92,1.56,1.12,2.1,1.38,1,.68,1.15,2.08,1.66,2.36],night?"#5b5375":"#bc8181");
  ridge([.7,.34,.2,.3,.43,.22,.52,.9,1.22,.8,.42,.3,.66,1.32,1.1],night?"#393e62":"#796782");
  ridge([.68,.22,.08,.12,.19,.52,.33,.15,.11,.44,.72],"#384564",4);
  const water = ctx.createLinearGradient(0,lake,0,h);
  water.addColorStop(0,night?"#b48495":"#ffc083");
  water.addColorStop(1,"#3d5977");
  rect(0,lake,w,h-lake,water);
  for(let i=0;i<w*2;i++){
    const x=rand()*w, y=lake+rand()*(h-lake);
    rect(x,y,1+rand()*8,1,Math.abs(x-xSun)<rand()*radius?light:rand()<.5?"#fff1c430":"#28376233");
  }
  ridge([.31,.04,-.23,-.33,-.28,-.48,-.6,-.9,-.85,-.35,.17],"#223653",5);
  for(let i=0;i<w;i++){
    const x=Math.floor(rand()*w), edge=Math.abs(x/w-.53)*2;
    const base=h-Math.floor((h-lake)*(.05+.72*edge**5));
    rect(x,base,3,h-base,ink);
    if(rand()<.38) pine(x,base,Math.round((.03+rand()*.32)*radius*(.4+edge**6*4)),ink);
  }
  for(let x=0;x<w;x++){
    const edge=Math.abs(x/w-.53)*2;
    rect(x,h-Math.floor((h-lake)*(.05+.72*edge**5)),1,h,ink);
  }
}
new ResizeObserver(paint).observe(canvas);
dark.addEventListener("change",paint);
