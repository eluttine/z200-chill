M: MODULE
  SYN max_n = 256;
  DCL line CHARS;
  DCL text TEXT(64);
  DCL n INT;
  DCL a ARRAY (1:max_n, 1:max_n) LONG_INT;
  DCL b ARRAY (1:max_n, 1:max_n) LONG_INT;
  DCL c ARRAY (1:max_n, 1:max_n) LONG_INT;
  DCL i INT;
  DCL j INT;
  DCL k INT;
  DCL sum LONG_INT INIT := 0;

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    DO FOR j := 1 TO n;
      a(i, j) := LONG_INT(i + j);
      b(i, j) := LONG_INT(i - j);
    OD;
  OD;

  DO FOR i := 1 TO n;
    DO FOR j := 1 TO n;
      c(i, j) := 0;
      DO FOR k := 1 TO n;
        c(i, j) := c(i, j) + a(i, k) * b(k, j);
      OD;
      sum := sum + c(i, j);
    OD;
  OD;

  WRITETEXT(text, "%C", sum);
  WRITELINE(text);
END M;
