export default {
  name:'Pixel',fill:'#393858',edge:'#26243d',paint:'#fff5ce',
  arrow:'M-50 -10H0V-20H-10V-35H10V-25H22V-15H35V-5H48V5H35V15H22V25H10V35H-10V20H0V10H-50Z',
  dash:[.5,.375],weight:.125,solid:'#ffc986',ink:'#fff8c4',
  texture:[8,.19,.16],
  detail:'Stepped arrows, equal-length dashes and lavender edge blocks that follow the bend.',
  cost:'The block pattern loses detail when a lane is only a few pixels wide.',
  surface({line,lanes}) {
    for(const side of [.065,lanes-.065]){
      line(side,.14,'#66628c')
      line(side,.14,'#c9bedf',[.375,.125])
    }
  }
}
