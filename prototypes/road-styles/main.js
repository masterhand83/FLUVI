import {render} from './map.js'
import pixel from './pixel.js'
import fine from './fine.js'
import chunk from './chunk.js'
import rails from './rails.js'
import grid from './grid.js'

const comparison=document.querySelector('dialog')
document.getElementById('compare').onclick=()=>comparison.showModal()
const variants=[pixel,fine,chunk,rails,grid].map(style=>()=>{
  render(style)
  return `<div><small>PIXEL ART</small><h2>${style.name}</h2></div>
    <p>${style.detail}</p><p><strong>Trade-off</strong> · ${style.cost}</p>`
})
const stage=document.getElementById('stage')
const picker=document.querySelector('.proto-picker')
const highlight=picker.querySelector('.proto-picker-highlight')
const items=[...picker.querySelectorAll('.proto-picker-item')]
let current=0
function moveHighlight(){
  const el=items[current]
  highlight.style.width=el.offsetWidth+'px'
  highlight.style.transform=`translateX(${el.offsetLeft}px)`
}
function mount(i){stage.innerHTML=variants[i]()}
function setActive(i){
  if(i<0||i>=variants.length)return
  current=i
  items.forEach((el,j)=>{
    el.toggleAttribute('data-active',j===i)
    if(j===i)el.setAttribute('aria-current','true')
    else el.removeAttribute('aria-current')
  })
  moveHighlight()
  const url=new URL(location)
  url.searchParams.delete('group')
  url.searchParams.set('v',i+1)
  history.replaceState(null,'',url)
  mount(i)
}
window.addEventListener('resize',moveHighlight)
document.addEventListener('keydown',e=>{
  if(comparison.open)return
  if(/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)||e.target.isContentEditable)return
  if(e.metaKey||e.ctrlKey||e.altKey||e.shiftKey)return
  const num=parseInt(e.key,10)
  if(num>=1&&num<=variants.length)setActive(num-1)
  else if(e.key==='ArrowRight')setActive((current+1)%variants.length)
  else if(e.key==='ArrowLeft')setActive((current-1+variants.length)%variants.length)
  else if(e.key==='r'||e.key==='R')mount(current)
})
items.forEach((el,i)=>el.addEventListener('click',()=>setActive(i)))
const params=new URLSearchParams(location.search)
const requested=params.has('group')?1:parseInt(params.get('v'),10)
setActive(requested>=1&&requested<=variants.length?requested-1:0)
requestAnimationFrame(()=>requestAnimationFrame(()=>picker.setAttribute('data-ready','')))
