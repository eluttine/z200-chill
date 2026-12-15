M: MODULE
  DCL t TIME;
  DCL year INT;
  DCL month INT;
  DCL day INT;
  DCL hour INT;
  DCL minute INT;
  DCL second INT;
  DCL minute2 INT;
  DCL second2 INT;
  DCL second3 INT;

  t := ABSTIME(2024, 3, 15, 12, 30, 45);
  INTTIME(t, year, month, day, hour, minute, second);
  ASSERT year = 2024;
  ASSERT month = 3;
  ASSERT day = 15;
  ASSERT hour = 12;
  ASSERT minute = 30;
  ASSERT second = 45;

  INTTIME(t, minute2, second2);
  ASSERT minute2 = 30;
  ASSERT second2 = 45;

  INTTIME(t, second3);
  ASSERT second3 = 45;

  WRITELINE("inttime ok");
END M;
