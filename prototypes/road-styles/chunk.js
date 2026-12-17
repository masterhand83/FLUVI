export default {
  name:'Chunk',fill:'#3e3655',edge:'#241d36',paint:'#fff1cd',solid:'#ffb57b',ink:'#fff0ac',
  arrow:'M-48 -12H0V-36H16V-24H32V-12H48V12H32V24H16V36H0V12H-48Z',
  texture:[5,.24,.18],dash:[.4,.4],weight:.18,
  detail:'Large pixels, thick arrows and short bars keep the markings visible at a distance.',
  cost:'The coarse texture draws attention away from small vehicles.',
  surface({line,lanes}){
    for(const side of [.085,lanes-.085]) line(side,.17,'#c7a2d5',[.4,.2])
  }
}
