M: MODULE
  NEWMODE T = STRUCT(
    CASE OF
      (1): a INT,
      (2): b CHAR
    ESAC
  );
  DCL t T;
  t := [1];
END M;
