const pixel = {
  name: 'Pixel',
  summary: 'Pixel art on a 20 × 20 grid. The car has four square tires, and the motorcycle has two wheels and a crossbar.',
  tradeoff: 'At overview scale, separate pixels blend into larger blocks.',
  car: [
    ['M20 20H35V30H20ZM20 70H35V80H20ZM65 20H80V30H65ZM65 70H80V80H65Z', 'tyre'],
    ['M15 25H85V30H90V70H85V75H15V70H10V30H15Z'],
    ['M15 65H85V75H15Z', 'shade'],
    ['M25 35H65V40H70V60H65V65H25V60H20V40H25Z', 'glass'],
    ['M30 40H55V60H30Z', 'shine'],
    ['M75 40H85V60H75Z', 'shade'],
    ['M85 30H90V40H85ZM85 60H90V70H85Z', 'light'],
    ['M10 30H15V40H10ZM10 60H15V70H10Z', 'tail'],
  ],
  bike: [
    ['M10 45H30V55H10ZM70 45H90V55H70Z', 'tyre'],
    ['M25 45H35V40H45V45H50V40H65V45H80V55H65V60H50V55H45V60H35V55H25Z'],
    ['M35 45H50V55H35Z', 'saddle'],
    ['M50 40H60V45H50Z', 'shine'],
    ['M65 35H70V45H75V55H70V65H65Z', 'steel'],
    ['M75 45H80V55H75Z', 'light'],
  ],
};
