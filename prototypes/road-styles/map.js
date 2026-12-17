import scenes from './paths.js'

const canvas = document.querySelector('canvas')
const ctx = canvas.getContext('2d')
const el = id => document.getElementById(id)
const view = el('view'), angle = el('angle')
let style, zoom = 1, x = 0, y = 0, scale, pending

// Build two batches of squares in local tangent/normal coordinates.
function pixels({points,lanes,length}, [density,coverage]){
  const batches=[new Path2D(),new Path2D()]
  let seed=123
  const random=()=> (seed=seed*16807%2147483647)/2147483647
  const columns=length*density
  for(let col=0;col<columns;col++){
    const station=(col+.5)*(points.length-1)/columns
    const i=Math.floor(station), t=station-i
    const a=points[i], b=points[i+1]
    const x=a[0]+(b[0]-a[0])*t, y=a[1]+(b[1]-a[1])*t
    const dx=a[2]+(b[2]-a[2])*t-x, dy=a[3]+(b[3]-a[3])*t-y
    const k=1/(Math.hypot(dx,dy)*density)
    const nx=dx*k, ny=dy*k
    for(let row=0;row<lanes*density;row++){
      if(random()>=coverage) continue
      const path=batches[random()<.5?0:1]
      const u=x+row*nx-ny/2, v=y+row*ny+nx/2
      path.moveTo(u,v)
      path.lineTo(u+ny,v-nx)
      path.lineTo(u+ny+nx,v-nx+ny)
      path.lineTo(u+nx,v+ny)
      path.closePath()
    }
  }
  return batches
}

// Cache paths per exported geometry. Only visible streets need detail paths.
function point([x,y,u,v],t) {
  return [x+(u-x)*t, y+(v-y)*t]
}
function prepare(road) {
  const {points,lanes} = road
  const surface = new Path2D()
  let left=Infinity, top=Infinity, right=-Infinity, bottom=-Infinity
  for (const [a,b,c,d] of points) {
    surface.lineTo(a,b)
    left=Math.min(left,a,c); right=Math.max(right,a,c)
    top=Math.min(top,b,d); bottom=Math.max(bottom,b,d)
  }
  for(let i=points.length-1;i>=0;i--) surface.lineTo(points[i][2],points[i][3])
  surface.closePath()
  const paths = new Map()
  function line(lane,width,color,dash=[],cap='butt') {
    if(!paths.has(lane)){
      const path = new Path2D()
      for(const row of points) path.lineTo(...point(row,lane/lanes))
      paths.set(lane,path)
    }
    ctx.lineWidth=width
    ctx.lineCap=cap
    ctx.strokeStyle=color
    ctx.setLineDash(dash)
    ctx.stroke(paths.get(lane))
  }
  function cross(step,width,color){
    ctx.lineCap='butt'
    const key='joints'+step
    if(!paths.has(key)){
      const path=new Path2D()
      for(let i=0;i<road.length;i+=step){
        const [a,b,c,d]=points[Math.round(i*(points.length-1)/road.length)]
        path.moveTo(a,b); path.lineTo(c,d)
      }
      paths.set(key,path)
    }
    ctx.setLineDash([])
    ctx.strokeStyle=color
    ctx.lineWidth=width
    ctx.stroke(paths.get(key))
  }
  return {left,right,top,bottom,surface,lanes,line,cross}
}

function draw(){
  pending=0
  const w=canvas.clientWidth,h=canvas.clientHeight
  const ratio=Math.min(devicePixelRatio,2)
  if(canvas.width!==Math.round(w*ratio)||canvas.height!==Math.round(h*ratio)){
    canvas.width=Math.round(w*ratio); canvas.height=Math.round(h*ratio)
  }
  const scene=Number(view.value)
  const roads=scenes[scene===4?4+(Number(angle.value)+60)/3:scene]
  const bend=roads[0].cache??=prepare(roads[0])
  const [cx,cy,width,height]=[
    [278,163,48,26],[10,10,10,10],[10,10,24,24],[10,1,23,5],
    [(bend.left+bend.right)/2,(bend.top+bend.bottom)/2,31,bend.bottom-bend.top+3]
  ][scene]
  scale=Math.min(w/width,h/height)*zoom
  el('scale').textContent=`${scale.toFixed(1)} px / cell`
  el('degrees').textContent=angle.value+'°'
  el('bend').hidden=scene!==4
  el('experiment').hidden=scene!==3
  const dashedPreview=scene===3 && el('dashes').checked
  const arrows=el('directions').checked
  ctx.resetTransform()
  ctx.clearRect(0,0,canvas.width,canvas.height)
  ctx.scale(ratio,ratio)
  ctx.translate(w/2+x,h/2+y)
  ctx.scale(scale,scale)
  ctx.translate(-cx,-cy)
  ctx.lineJoin='round'
  const visible=[]
  for(const road of roads){
    const r=road.cache??=prepare(road)
    if((r.left-cx)*scale+x>w/2+2 || (r.right-cx)*scale+x< -w/2-2 ||
       (r.top-cy)*scale+y>h/2+2 || (r.bottom-cy)*scale+y< -h/2-2) continue
    visible.push(road)
    ctx.fillStyle=style.fill
    ctx.fill(r.surface)
    if(scale>=10){
      ctx.save()
      ctx.clip(r.surface)
      if(scale>=style.texture[0]*1.5){
        if(r.texture!==style.texture){
          r.batches=pixels(road,style.texture)
          r.texture=style.texture
        }
        ctx.globalAlpha=style.texture[2]
        ctx.fillStyle='black'
        ctx.fill(r.batches[0])
        ctx.fillStyle='white'
        ctx.fill(r.batches[1])
        ctx.globalAlpha=1
      }
      style.surface?.(r)
      ctx.restore()
    }
    // Paint before the next street so overlapping streets keep map order.
    if(arrows){
      const arrow=style.path??=new Path2D(style.arrow)
      ctx.save()
      ctx.clip(r.surface)
      ctx.fillStyle=style.ink
      for(const [a,b,rotation] of road.arrows){
        ctx.save()
        ctx.translate(a,b)
        ctx.rotate(rotation)
        ctx.scale(.0086,.0086)
        ctx.fill(arrow)
        ctx.restore()
      }
      ctx.restore()
    }
    r.line(0,style.width??.08,style.edge)
    road.dashed.forEach((dash,i)=>{
      if(!dash && !dashedPreview) r.line(i+1,.08,style.solid)
      else if(scale<7) r.line(i+1,.1,style.paint,[.9,.6])
      else r.line(i+1,style.weight??.08,style.paint,style.dash??[.9,.6],style.cap)
    })
    r.line(r.lanes,style.width??.08,style.edge)
  }
  if(el('traffic').checked) for(const road of visible){
    road.cars.forEach(([a,b,rotation],i)=>{
      ctx.save()
      ctx.translate(a,b);ctx.rotate(rotation)
      ctx.fillStyle='#161821';ctx.fillRect(-.31,-.32,.6,.64)
      ctx.fillStyle=['#ff493a','#ffa614','#1fd959','#1999ff','#cc40f2','#ffe327'][i%6]
      ctx.fillRect(-.42,-.25,.84,.5)
      ctx.fillStyle='#253240'
      ctx.fillRect(-.32,-.2,.085,.4);ctx.fillRect(.1,-.2,.13,.4)
      ctx.fillStyle='#ffffff60';ctx.fillRect(-.21,-.18,.28,.36)
      ctx.fillStyle='white';ctx.fillRect(.35,-.2,.07,.1);ctx.fillRect(.35,.1,.07,.1)
      ctx.restore()
    })
  }
}
function refresh(){if(style && !pending) pending=requestAnimationFrame(draw)}
export function render(next){style=next;draw()}
function fit(){zoom=1;x=y=0;refresh()}
function magnify(factor,dx=0,dy=0){
  const next=Math.max(.05,Math.min(10,zoom*factor))
  x=dx+(x-dx)*next/zoom;y=dy+(y-dy)*next/zoom
  zoom=next;refresh()
}
el('plus').onclick=()=>magnify(1.4)
el('minus').onclick=()=>magnify(1/1.4)
el('fit').onclick=view.onchange=fit
angle.oninput=el('traffic').onchange=el('directions').onchange=el('dashes').onchange=refresh
if(new URLSearchParams(location.search).get('view')==='opposing') view.value='3'
canvas.onwheel=e=>{
  e.preventDefault()
  magnify(Math.exp(-e.deltaY*.0015),e.offsetX-canvas.clientWidth/2,e.offsetY-canvas.clientHeight/2)
}
canvas.onpointerdown=e=>canvas.setPointerCapture(e.pointerId)
canvas.onpointermove=e=>{
  if(canvas.hasPointerCapture(e.pointerId)){
    x+=e.movementX;y+=e.movementY;refresh()
  }
}
new ResizeObserver(refresh).observe(canvas)
