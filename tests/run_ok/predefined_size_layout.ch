M: MODULE
  NEWMODE Cell = STRUCT (value INT, weight LONG_INT);
  DCL s CHARS(8) VARYING;
  DCL values ARRAY (1:3) INT;
  DCL cell Cell;
  DCL t TEXT(20);
  DCL ps POWERSET INT;
  ASSERT SIZE(s) = 8;
  ASSERT SIZE(values) = 24;
  ASSERT SIZE(cell) = 16;
  ASSERT SIZE(t) = 88;
  ASSERT SIZE(ps) = 16;
  WRITELINE("size full ok");
END M;
