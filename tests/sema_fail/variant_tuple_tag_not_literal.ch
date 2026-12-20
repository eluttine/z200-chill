M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT,
      ELSE b CHAR
    ESAC
  );
  DCL v V;
  DCL n INT INIT := 1;
  v := [n, 5];
END M;
