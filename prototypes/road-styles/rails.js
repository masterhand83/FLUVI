export default {
  name:'Rails',fill:'#292943',edge:'#211c34',paint:'#cbf8ff',solid:'#ffbfb5',ink:'#9effef',
  arrow:'M-48 -30H-28V-20H-18V-10H-8V10H-18V20H-28V30H-48V20H-38V10H-28V-10H-38V-20H-48ZM0 -30H20V-20H30V-10H40V10H30V20H20V30H0V20H10V10H20V-10H10V-20H0Z',
  texture:[8,.12,.125],dash:[.75,.5],weight:.105,
  detail:'Continuous cyan rails frame the road. Twin pixel chevrons show travel direction.',
  cost:'The bright rails can make intersections look busy.',
  surface({line,lanes}){
    for(const side of [.075,lanes-.075]){
      line(side,.15,'#506389')
      line(side,.065,'#a6f3ed')
    }
  }
}
