M: MODULE
  SYN max_n = 1000000;
  DCL line CHARS;
  DCL n INT;
  DCL values ARRAY (1:max_n) LONG_INT;
  DCL i INT;
  DCL sum LONG_INT INIT := 0;

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    values(i) := LONG_INT(i);
    sum := sum + values(i);
  OD;

  ASSERT sum = (LONG_INT(n) * (LONG_INT(n) + 1)) / 2;
  WRITELINE("array-sum ok");
END M;
