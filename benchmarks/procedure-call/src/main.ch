M: MODULE
  DCL line CHARS;
  DCL n INT;
  DCL output TEXT(64);

  Fib: PROC (x INT) RETURNS (INT);
    IF x < 2 THEN
      RETURN (x);
    FI;
    RETURN (Fib(x - 1) + Fib(x - 2));
  END Fib;

  line := READLINE();
  READTEXT(line, "%C", n);
  WRITETEXT(output, "%C", Fib(n));
  WRITELINE(output);
END M;
