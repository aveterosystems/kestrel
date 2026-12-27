//! The circuits.

pub const CIRCUITS: &[(&str, &str)] = &[
    ("ldo", LDO),
    ("buck", BUCK),
    ("filter", FILTER),
    ("microcontroller", MICROCONTROLLER),
    ("usb", USB),
    ("sensor", SENSOR),
    ("relay", RELAY),
    ("node", NODE),
    ("board", BOARD),
];

const LDO: &str = "
power GND +3V3 PWR_FLAG
J1 Connector_Generic:Conn_01x02 Input
U1 Regulator_Linear:AMS1117-3.3 AMS1117-3.3
C1 Device:C 10uF
C2 Device:C 22uF
C3 Device:C 100nF
R1 Device:R 1k
D1 Device:LED Green
VIN = J1.1 C1.1 U1.3
GND = J1.2 C1.2 U1.1 C2.2 C3.2 D1.1
+3V3 = U1.2 C2.1 C3.1 R1.1
_ = R1.2 D1.2
";

const BUCK: &str = "
power GND +12V +5V
U1 Regulator_Switching:TPS54302 TPS54302
C1 Device:C 10uF
C2 Device:C 100nF
C3 Device:C 100nF
L1 Device:L 10uH
C4 Device:C 22uF
C5 Device:C 22uF
R1 Device:R 100k
R2 Device:R 13.3k
R3 Device:R 511k
R4 Device:R 105k
C6 Device:C 75pF
+12V = C1.1 C2.1 U1.3 R3.1
GND = C1.2 C2.2 U1.1 R4.2 C4.2 C5.2 R2.2
EN = R3.2 R4.1 U1.5
SW = U1.2 L1.1 C3.2
_ = U1.6 C3.1
+5V = L1.2 C4.1 C5.1 R1.1 C6.1
FB = U1.4 R1.2 R2.1 C6.2
";

const FILTER: &str = "
power GND +5V VDD
J1 Connector_Generic:Conn_01x02 In
J2 Connector_Generic:Conn_01x02 Out
U1 Amplifier_Operational:LM358 LM358
C1 Device:C 1uF
R1 Device:R 10k
R2 Device:R 10k
C2 Device:C 10nF
C3 Device:C 22nF
R3 Device:R 10k
R4 Device:R 4.7k
R5 Device:R 100k
R6 Device:R 100k
C4 Device:C 100nF
C5 Device:C 10uF
_ = J1.1 C1.1
_ = C1.2 R1.1
_ = R1.2 R2.1 C3.1
_ = R2.2 C2.1 U1.3
OUT = U1.1 C3.2 R3.1 J2.1
_ = R3.2 U1.2 R4.1
VREF = R4.2 U1.7 U1.6 C2.2
_ = R5.2 R6.1 U1.5 C5.1
+5V = R5.1 U1.8 C4.1
GND = R6.2 U1.4 C4.2 J1.2 J2.2 C5.2
";

const MICROCONTROLLER: &str = "
power GND +3V3
U1 MCU_ST_STM32F1:STM32F103C8Tx STM32F103C8T6
C1 Device:C 100nF
C2 Device:C 100nF
C3 Device:C 100nF
C4 Device:C 100nF
C5 Device:C 4.7uF
Y1 Device:Crystal 8MHz
C6 Device:C 18pF
C7 Device:C 18pF
R1 Device:R 10k
C8 Device:C 100nF
SW1 Switch:SW_Push Reset
R2 Device:R 10k
R3 Device:R 330
D1 Device:LED Status
J1 Connector_Generic:Conn_01x04 SWD
+3V3 = U1.1 U1.24 U1.36 U1.48 U1.9 C1.1 C2.1 C3.1 C4.1 C5.1 R1.1 J1.1
GND = U1.23 U1.35 U1.47 U1.8 C1.2 C2.2 C3.2 C4.2 C5.2 C6.2 C7.2 C8.2 SW1.2 R2.2 D1.1 J1.4
_ = U1.5 Y1.1 C6.1
_ = U1.6 Y1.2 C7.1
NRST = U1.7 R1.2 C8.1 SW1.1
_ = U1.44 R2.1
LED = U1.2 R3.1
_ = R3.2 D1.2
SWDIO = U1.34 J1.2
SWCLK = U1.37 J1.3
I2C_SCL = U1.42
I2C_SDA = U1.43
UART_TX = U1.30
UART_RX = U1.31
x = U1.3 U1.4 U1.10 U1.11 U1.12 U1.13 U1.14 U1.15 U1.16 U1.17 U1.18 U1.19 U1.20 U1.21 U1.22 U1.25 U1.26 U1.27
x = U1.28 U1.29 U1.32 U1.33 U1.38 U1.39 U1.40 U1.41 U1.45 U1.46
";

const USB: &str = "
power GND VBUS
J1 Connector:USB_C_Receptacle_USB2.0_16P USB-C
U1 Power_Protection:USBLC6-2SC6 USBLC6-2SC6
R1 Device:R 5.1k
R2 Device:R 5.1k
C1 Device:C 4.7uF
F1 Device:Fuse 500mA
C2 Device:C 10nF
R3 Device:R 1M
_ = J1.A4 J1.B4 J1.A9 J1.B9 F1.1
VBUS = F1.2 C1.1 U1.5
GND = J1.A1 J1.B1 J1.A12 J1.B12 R1.2 R2.2 C1.2 U1.2 C2.2 R3.2
_ = J1.A5 R1.1
_ = J1.B5 R2.1
_ = J1.A6 J1.B6 U1.1
_ = J1.A7 J1.B7 U1.3
USB_D+ = U1.6
USB_D- = U1.4
SHIELD = J1.SH C2.1 R3.1
x = J1.A8 J1.B8
";

const SENSOR: &str = "
power GND +3V3
U1 Sensor:BME280 BME280
R1 Device:R 4.7k
R2 Device:R 4.7k
C1 Device:C 100nF
C2 Device:C 100nF
J1 Connector_Generic:Conn_01x04 I2C
+3V3 = U1.8 U1.6 U1.2 R1.1 R2.1 C1.1 C2.1 J1.1
GND = U1.1 U1.7 U1.5 C1.2 C2.2 J1.4
SDA = U1.3 R1.2 J1.2
SCL = U1.4 R2.2 J1.3
";

const RELAY: &str = "
power GND +5V
J1 Connector_Generic:Conn_01x02 Control
R1 Device:R 1k
R2 Device:R 10k
Q1 Transistor_BJT:MMBT3904 MMBT3904
K1 Relay:G5LE-1 G5LE-1
D1 Device:D 1N4148
J2 Connector_Generic:Conn_01x03 Load
CTRL = J1.1 R1.1
_ = R1.2 R2.1 Q1.1
GND = J1.2 R2.2 Q1.2
_ = Q1.3 K1.2 D1.2
+5V = K1.5 D1.1
_ = K1.1 J2.2
_ = K1.4 J2.1
_ = K1.3 J2.3
";

const NODE: &str = "
power GND +3V3 VBUS
[USB-C power input]
J1 Connector:USB_C_Receptacle_PowerOnly_6P USB-C
R1 Device:R 5.1k
R2 Device:R 5.1k
VBUS = J1.A9 J1.B9
_ = J1.A5 R1.1
_ = J1.B5 R2.1
[3.3 V supply]
U1 Regulator_Linear:AP2112K-3.3 AP2112K-3.3
C1 Device:C 1uF
C2 Device:C 1uF
VBUS = U1.1 U1.3 C1.1
+3V3 = U1.5 C2.1
[Microcontroller]
U2 MCU_Microchip_ATtiny:ATtiny402-SS ATtiny402
C3 Device:C 100nF
J2 Connector:Conn_01x03_Pin UPDI
+3V3 = U2.1 C3.1 J2.2
UPDI = U2.6 J2.1
SDA = U2.4
SCL = U2.5
LED = U2.7
x = U2.2 U2.3
[Status LED]
D1 Device:LED Green
R3 Device:R 1k
LED = R3.1
_ = R3.2 D1.2
[Humidity sensor]
U3 Sensor_Humidity:SHT4x SHT40
C4 Device:C 100nF
+3V3 = U3.3 C4.1
SDA = U3.1
SCL = U3.2
[I2C]
R4 Device:R 4.7k
R5 Device:R 4.7k
J3 Connector:Conn_01x04_Pin I2C
+3V3 = R4.1 R5.1 J3.1
SDA = R4.2 J3.3
SCL = R5.2 J3.4
GND = J1.A12 J1.B12 J1.SH R1.2 R2.2 U1.2 C1.2 C2.2 U2.8 C3.2 J2.3 D1.1 U3.4 C4.2 J3.2
";

const BOARD: &str = "
power GND +3V3 +5V VBUS
[USB]
J1 Connector:USB_C_Receptacle_USB2.0_16P USB-C
R1 Device:R 5.1k
R2 Device:R 5.1k
U2 Interface_USB:FT232RL FT232RL
C10 Device:C 100nF
C11 Device:C 100nF
VBUS = J1.A4 J1.B4 J1.A9 J1.B9 U2.20 C10.1
_ = J1.A5 R1.1
_ = J1.B5 R2.1
USB_D+ = J1.A6 J1.B6 U2.15
USB_D- = J1.A7 J1.B7 U2.16
_ = U2.17 C11.1 U2.4
UART_TX = U2.5
UART_RX = U2.1
x = J1.A8 J1.B8 U2.2 U2.3 U2.6 U2.9 U2.10 U2.11 U2.12 U2.13 U2.14 U2.19 U2.22 U2.23 U2.27 U2.28
[Supply]
U3 Regulator_Linear:AMS1117-3.3 AMS1117-3.3
C1 Device:C 10uF
C2 Device:C 22uF
D1 Device:D_Schottky SS14
VBUS = D1.2
+5V = D1.1 C1.1 U3.3
+3V3 = U3.2 C2.1
[Controller]
U1 MCU_Microchip_ATmega:ATmega328P-A ATmega328P-A
C3 Device:C 100nF
C4 Device:C 100nF
C5 Device:C 100nF
Y1 Device:Crystal 16MHz
C6 Device:C 22pF
C7 Device:C 22pF
R3 Device:R 10k
+3V3 = U1.4 U1.6 U1.18 C3.1 C4.1 R3.1
_ = U1.20 C5.1
_ = U1.7 Y1.1 C6.1
_ = U1.8 Y1.2 C7.1
RESET = U1.29 R3.2
SDA = U1.27
SCL = U1.28
UART_RX = U1.30
UART_TX = U1.31
RELAY = U1.32
LED = U1.17
x = U1.19 U1.22 U1.23 U1.24 U1.25 U1.26 U1.1 U1.2 U1.9 U1.10 U1.11 U1.12 U1.13 U1.14 U1.15 U1.16
[Sensor]
U4 Sensor_Temperature:TMP102xxDRL TMP102
R4 Device:R 4.7k
R5 Device:R 4.7k
C8 Device:C 100nF
+3V3 = U4.5 R4.1 R5.1 C8.1
SDA = U4.6 R4.2
SCL = U4.1 R5.2
ALERT = U4.3
[Relay]
R6 Device:R 1k
R7 Device:R 10k
Q1 Transistor_BJT:MMBT3904 MMBT3904
K1 Relay:G5LE-1 G5LE-1
D2 Device:D 1N4148
J2 Connector_Generic:Conn_01x03 Load
RELAY = R6.1
_ = R6.2 R7.1 Q1.1
_ = Q1.3 K1.2 D2.2
+5V = K1.5 D2.1
_ = K1.1 J2.2
_ = K1.4 J2.1
_ = K1.3 J2.3
[Status]
R8 Device:R 330
D3 Device:LED Green
LED = R8.1
_ = R8.2 D3.2
GND = J1.A1 J1.B1 J1.A12 J1.B12 J1.SH R1.2 R2.2 U2.7 U2.18 U2.21 U2.25 U2.26 C10.2 C11.2 U3.1 C1.2 C2.2
GND = U1.3 U1.5 U1.21 C3.2 C4.2 C5.2 C6.2 C7.2 U4.2 U4.4 C8.2 R7.2 Q1.2 D3.1
";
