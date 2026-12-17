export default {
  name:'Grid',fill:'#35314d',edge:'#8279a9',paint:'#fff1d5',solid:'#ffc188',ink:'#ffeda3',
  arrow:'M-44 -8H-28V8H-44ZM-20 -8H0V-32H12V-22H24V-12H36V-6H46V6H36V12H24V22H12V32H0V8H-20Z',
  texture:[8,.12,.14],dash:[.25,.25],weight:.14,
  detail:'Dark seams separate cells. A square tail and a stepped arrowhead mark each direction.',
  cost:'The extra seams add visual density on multi-lane roads.',
  surface({line,lanes,cross}){
    for(let i=0;i<lanes;i++) line(i+.5,.94,'#958bd01c')
    cross(1,.055,'#262338')
  }
}
